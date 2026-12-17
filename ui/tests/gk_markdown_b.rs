//! GPUI-Kit's Markdown support tests (markdown/code_highlight.rs,
//! inline_style.rs, parser.rs, selection.rs, style.rs), ported: the same
//! names and the same behavior, through craft_ui's parser
//! (`craft_ui::markdown`), its highlighter (`craft_ui::highlight`) and the
//! kit's `Markdown` in a headless window. See
//! `tests/gpuikit/markdown_b.ledger` for the ones that do not apply here or
//! that craft_ui lacks.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::highlight::{tokens, Language, Token};
use craft_ui::markdown::{inlines, parse, plain, Align, Block, Inline};
use craft_ui::prelude::*;
use craft_ui::render::PaintOp;
use craft_ui::rx::{self, components::*};
use craft_ui::style::Background;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// A document in a window, its source a host cell the test can change,
/// and the addresses of the links clicked.
fn doc(source: HostCell<String>, links: Rc<RefCell<Vec<String>>>) -> Harness {
    Harness::rx(600.0, 800.0, move |cx| {
        let text = cx.input(source.peek());
        let s = source.clone();
        cx.effect(move |cx| s.get(cx), move |cx, v| cx[text] = v);
        let l = links.clone();
        rx::column().child(Markdown::new(text).on_link(move |_, url| l.borrow_mut().push(String::from(url)))).into()
    })
}

fn show(source: &str) -> Harness { doc(HostCell::new(String::from(source)), Default::default()) }

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

/// One painted glyph run: its font, color, slant, glyph count and baseline.
#[derive(Debug, Clone, Copy)]
struct Run { font: u32, color: Rgba, skew: f32, count: u32, left: f32, baseline: f32 }

/// The glyph runs and the thin solid quads (decorations) a scene paints.
fn painted(scene: &craft_ui::render::Scene) -> (Vec<Run>, Vec<(Bounds, Rgba)>) {
    let (mut runs, mut quads) = (Vec::new(), Vec::new());
    for op in &scene.ops {
        match op {
            PaintOp::Glyphs { font, color, skew, start, end, .. } => {
                let first = scene.glyphs.get(*start as usize);
                runs.push(Run { font: *font, color: *color, skew: *skew, count: end - start, left: first.x, baseline: first.y });
            }
            PaintOp::Quad { bounds, background: Some(Background::Solid(color)), .. } if bounds.height <= 3.0 => quads.push((*bounds, *color)),
            _ => {}
        }
    }
    (runs, quads)
}

/// A theme token's color in the light theme the harness paints with.
fn token(color: craft_ui::style::Color) -> Rgba {
    match color {
        craft_ui::style::Color::Token(t, _) => Theme::light().color(t),
        other => panic!("not a token: {other:?}"),
    }
}

/// GPUI-Kit's guard: sorted, non-empty, non-overlapping ranges on char
/// boundaries, inside the text.
fn assert_well_formed(text: &str, highlights: &[(Range<usize>, Token)]) {
    let mut previous_end = 0;
    for (range, _) in highlights {
        assert!(range.start < range.end, "empty range {range:?}");
        assert!(range.start >= previous_end, "range {range:?} overlaps or precedes {previous_end}");
        assert!(range.end <= text.len(), "range {range:?} past end of text");
        assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end), "range {range:?} splits a codepoint");
        previous_end = range.end;
    }
}

// ---------------------------------------------------------- code_highlight

mod code_highlight {
    use super::*;

    #[test]
    fn highlights_are_well_formed() {
        let text = "fn main() {\n    println!(\"hello\");\n}\n";
        let highlights = tokens(Language::Rust, text);
        assert!(!highlights.is_empty(), "expected rust to highlight");
        assert_well_formed(text, &highlights);
    }

    #[test]
    fn multibyte_highlights_are_well_formed() {
        let text = "fn main() {\n    let grüße = \"héllo 🎉 wörld\";\n}\n";
        let highlights = tokens(Language::Rust, text);
        assert_well_formed(text, &highlights);
        assert!(highlights.iter().any(|(r, t)| *t == Token::String && &text[r.clone()] == "\"héllo 🎉 wörld\""), "{highlights:?}");
    }

    /// A block comment's second line is still the comment, and the line
    /// after it is code again.
    #[test]
    fn highlight_block_carries_state_across_lines() {
        let text = "/* opening\n   still a comment\n   closing */\nfn after() {}\n";
        let highlights = tokens(Language::Rust, text);
        assert_well_formed(text, &highlights);
        let line_two = text.find("still").unwrap();
        let covering = highlights.iter().find(|(range, _)| range.contains(&line_two));
        assert_eq!(covering.map(|c| c.1), Some(Token::Comment), "{highlights:?}");
        let after = text.find("fn after").unwrap();
        assert!(highlights.iter().any(|(r, t)| r.start == after && *t == Token::Keyword), "{highlights:?}");
    }

    #[test]
    fn unknown_language_renders_plain() {
        let language = Language::from_name("definitely-not-a-language");
        assert_eq!(language, Language::Plain);
        assert!(tokens(language, "some text").is_empty());
        // In a document: the code shows, in one plain run.
        let app = show("```definitely-not-a-language\nlet x = 1;\n```");
        let (runs, _) = painted(&app.paint_of("let x = 1;"));
        assert_eq!(runs.len(), 1, "{runs:?}");
    }

    #[test]
    fn empty_and_newlineless_blocks_are_safe() {
        assert!(tokens(Language::Rust, "").is_empty());
        let text = "let x = 1;";
        assert_well_formed(text, &tokens(Language::Rust, text));
        // And a document of an empty fence, or one with no newline at all.
        for source in ["```rust\n```", "```rust", "```rust\nlet x = 1;"] {
            let app = show(source);
            assert_eq!(nodes(&app, Role::Group).len(), 1, "{source:?}");
        }
    }

    /// The code's colors are on its glyphs only: nothing paints a fill
    /// behind its runs, over the block's own surface.
    #[test]
    fn no_span_carries_a_background() {
        let app = show("```rust\nfn main() {\n    let x = 1;\n}\n```");
        let scene = app.paint_of(Role::Group.labeled("rust"));
        let (runs, _) = painted(&scene);
        assert!(runs.len() > 3, "the code is colored: {runs:?}");
        let fills: Vec<_> = scene.ops.iter().filter(|op| matches!(op, PaintOp::Quad { background: Some(_), .. })).collect();
        assert!(fills.is_empty(), "{fills:?}");
    }

    /// A code block that did not change is not built (and highlighted)
    /// again: a document growing under it keeps the block's element.
    #[test]
    fn a_repeated_block_is_only_highlighted_once() {
        let source = HostCell::new(String::from("```rust\nfn main() {}\n```\n\nFirst"));
        let mut app = doc(source.clone(), Default::default());
        let code = nodes(&app, Role::Group)[0].id;
        let before = app.paint_of(Role::Group.labeled("rust"));
        source.set(String::from("```rust\nfn main() {}\n```\n\nFirst words, and more"));
        app.advance(0.0);
        assert!(app.exists("First words, and more"));
        assert_eq!(nodes(&app, Role::Group)[0].id, code, "the code block was kept");
        assert_eq!(painted(&app.paint_of(Role::Group.labeled("rust"))).0.iter().map(|r| r.color).collect::<Vec<_>>(),
            painted(&before).0.iter().map(|r| r.color).collect::<Vec<_>>());
    }

    /// The code's colors follow the app's theme: turning it dark colors
    /// the same code again, for the dark surface.
    #[test]
    fn changing_theme_re_highlights() {
        let app = show("```rust\nfn main() {}\n```");
        let light: Vec<Rgba> = painted(&app.paint_of("fn main() {}")).0.iter().map(|r| r.color).collect();
        env::set(env::Theme, Theme::dark().into());
        let dark: Vec<Rgba> = painted(&app.paint_of("fn main() {}")).0.iter().map(|r| r.color).collect();
        env::set(env::Theme, Theme::light().into());
        assert_eq!(light.len(), dark.len(), "the same runs");
        assert!(light.len() > 1);
        assert_ne!(light, dark, "expected different colors per theme");
    }

    #[test]
    fn case_is_folded() {
        assert_eq!(Language::from_name("Rust"), Language::Rust);
        assert_eq!(Language::from_name("JSON"), Language::Json);
        assert_eq!(Language::from_name("RS"), Language::Rust);
    }

    #[test]
    fn no_language_is_none() {
        // A bare fence names no language.
        assert_eq!(parse("```\nx\n```"), [Block::Code { language: None, text: String::from("x"), closed: true }]);
        assert_eq!(parse("```   \nx\n```"), [Block::Code { language: None, text: String::from("x"), closed: true }]);
        for name in ["", "   ", "text", "plaintext", "plain", "none", "txt", "TEXT"] {
            assert_eq!(Language::from_name(name), Language::Plain, "{name:?}");
        }
    }
}

// ------------------------------------------------------------ inline_style

mod inline_style {
    use super::*;

    fn text(s: &str) -> Inline { Inline::Text(String::from(s)) }

    /// Unmarked words are plain text, painted in one upright run with no
    /// decoration.
    #[test]
    fn test_inline_style_default() {
        assert_eq!(inlines("plain words"), [text("plain words")]);
        let app = show("plain words");
        let (runs, quads) = painted(&app.paint_of("plain words"));
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].skew, 0.0);
        assert!(quads.is_empty(), "{quads:?}");
    }

    #[test]
    fn test_inline_style_builders() {
        assert_eq!(inlines("**b**"), [Inline::Strong(vec![text("b")])]);
        assert_eq!(inlines("*i*"), [Inline::Emphasis(vec![text("i")])]);
        assert_eq!(inlines("~~s~~"), [Inline::Strike(vec![text("s")])]);
        let combined = inlines("***~~all~~***");
        let mut marks = Vec::new();
        let mut at: &[Inline] = &combined;
        while let [one] = at {
            match one {
                Inline::Strong(c) => { marks.push("strong"); at = c; }
                Inline::Emphasis(c) => { marks.push("emphasis"); at = c; }
                Inline::Strike(c) => { marks.push("strike"); at = c; }
                Inline::Text(t) => { assert_eq!(t, "all"); break; }
                other => panic!("{other:?}"),
            }
        }
        marks.sort();
        assert_eq!(marks, ["emphasis", "strike", "strong"], "{combined:?}");
    }

    /// Strong is the bold face, emphasis a slant, strikethrough a line
    /// through the words.
    #[test]
    fn test_inline_style_to_highlight() {
        let app = show("**bold**\n\n*italic*\n\n~~struck~~\n\nplain");
        let (runs, quads) = painted(&app.paint());
        assert_eq!(runs.iter().map(|r| r.count).collect::<Vec<_>>(), [4, 6, 6, 5], "{runs:?}");
        let (bold, italic, struck, plain) = (runs[0], runs[1], runs[2], runs[3]);
        assert_ne!(bold.font, plain.font, "bold has its own face");
        assert_eq!(bold.skew, 0.0);
        assert!(italic.skew > 0.0);
        assert_eq!(italic.font, plain.font, "emphasis changes no weight");
        assert_eq!(struck.font, plain.font);
        assert_eq!(quads.len(), 1, "one line through: {quads:?}");
        let (line, _) = quads[0];
        assert!(line.x >= struck.left - 0.01 && line.y < struck.baseline, "through the struck words: {line:?} {struck:?}");
    }

    #[test]
    fn test_rich_text_empty() {
        assert!(inlines("").is_empty());
        assert_eq!(plain(&[]), "");
        assert!(parse("").is_empty());
    }

    #[test]
    fn test_rich_text_push_plain() {
        assert_eq!(plain(&[text("Hello "), text("World")]), "Hello World");
        assert!(show("Hello World").exists("Hello World"));
    }

    /// Two runs of the same marks read and paint as one.
    #[test]
    fn test_rich_text_merge_same_style() {
        let parsed = inlines("**Hello** **World**");
        assert_eq!(plain(&parsed), "Hello World");
        let app = show("**Hello World**");
        let (runs, _) = painted(&app.paint_of("Hello World"));
        assert_eq!(runs.iter().map(|r| r.count).collect::<Vec<_>>(), [11]);
    }

    #[test]
    fn test_rich_text_different_styles() {
        let parsed = inlines("**Bold***Italic*");
        assert_eq!(parsed, [Inline::Strong(vec![text("Bold")]), Inline::Emphasis(vec![text("Italic")])]);
        assert_eq!(plain(&parsed), "BoldItalic");
        let app = show("**Bold***Italic*");
        let (runs, _) = painted(&app.paint_of("BoldItalic"));
        assert_eq!(runs.iter().map(|r| r.count).collect::<Vec<_>>(), [4, 6]);
        assert!(runs[0].font != runs[1].font || runs[0].skew != runs[1].skew);
    }

    /// The paragraph is one text; only "bold" (bytes 6..10) is bold.
    #[test]
    fn test_rich_text_highlights() {
        let app = show("Hello **bold** world");
        assert!(app.exists("Hello bold world"));
        let (runs, _) = painted(&app.paint_of("Hello bold world"));
        assert_eq!(runs.iter().map(|r| r.count).collect::<Vec<_>>(), [6, 4, 6]);
        assert_ne!(runs[1].font, runs[0].font);
        assert_eq!(runs[0].font, runs[2].font);
    }

    /// No empty runs: marks around words leave no empty text beside them.
    #[test]
    fn test_rich_text_skip_empty() {
        assert_eq!(inlines("**Text**"), [Inline::Strong(vec![text("Text")])]);
        assert!(inlines("a *b* c").iter().all(|i| !matches!(i, Inline::Text(t) if t.is_empty())));
        let (runs, _) = painted(&show("**Text**").paint_of("Text"));
        assert_eq!(runs.len(), 1);
    }

    /// Inline code shows without its backticks, in the code's own color,
    /// and only the code.
    #[test]
    fn test_code_span_styles_without_backticks() {
        let app = show("run `cargo test` first");
        assert!(app.exists("run cargo test first"));
        let (runs, _) = painted(&app.paint_of("run cargo test first"));
        assert_eq!(runs.iter().map(|r| r.count).collect::<Vec<_>>(), [4, 10, 6]);
        assert_eq!(runs[1].color, token(craft_ui::theme::colors().magenta));
        assert_ne!(runs[0].color, runs[1].color);
        assert_eq!(runs[0].color, runs[2].color);
    }

    /// Two links in a sentence: it stays one text, and each link opens
    /// its own address.
    #[test]
    fn test_link_spans_stay_inline_and_click_ranges_resolve() {
        let links: Rc<RefCell<Vec<String>>> = Default::default();
        let mut app = doc(HostCell::new(String::from("see [first](https://a.example) and [second](https://b.example)")), links.clone());
        assert!(app.exists("see first and second"));
        let named: Vec<String> = nodes(&app, Role::Link).into_iter().map(|n| n.name).collect();
        assert_eq!(named, ["first", "second"]);
        app.click(Role::Link.labeled("first"));
        app.click(Role::Link.labeled("second"));
        assert_eq!(*links.borrow(), ["https://a.example", "https://b.example"]);
    }

    #[test]
    fn test_adjacent_spans_of_different_links_do_not_merge() {
        let app = show("[one](https://a.example)[two](https://b.example)");
        let named: Vec<String> = nodes(&app, Role::Link).into_iter().map(|n| n.name).collect();
        assert_eq!(named, ["one", "two"]);
    }

    /// A link whose words are interrupted by emphasis is still one link.
    #[test]
    fn test_split_link_spans_merge_into_one_range() {
        let links: Rc<RefCell<Vec<String>>> = Default::default();
        let mut app = doc(HostCell::new(String::from("[very **bold** link](https://a.example)")), links.clone());
        let named: Vec<String> = nodes(&app, Role::Link).into_iter().map(|n| n.name).collect();
        assert_eq!(named, ["very bold link"]);
        app.click(Role::Link.labeled("very bold link"));
        assert_eq!(*links.borrow(), ["https://a.example"]);
    }

    #[test]
    fn test_link_styling_applies_color_and_underline() {
        let app = show("[link](https://a.example)");
        let (runs, quads) = painted(&app.paint_of("link"));
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].color, token(craft_ui::theme::colors().link));
        let underline = quads.iter().find(|q| q.0.y > runs[0].baseline);
        assert!(underline.is_some(), "an underline: {quads:?}");
        assert_eq!(underline.unwrap().1, runs[0].color);
    }

    /// Emptying the document drops its links too.
    #[test]
    fn test_clear_drops_links_too() {
        let source = HostCell::new(String::from("[x](https://a.example)"));
        let mut app = doc(source.clone(), Default::default());
        assert_eq!(nodes(&app, Role::Link).len(), 1);
        source.set(String::new());
        app.advance(0.0);
        assert!(nodes(&app, Role::Link).is_empty());
        assert!(!app.exists("x"));
    }
}

// ------------------------------------------------------------------ parser

mod parser {
    use super::*;

    /// Code whose fence closed (or indented code).
    fn code(language: Option<&str>, text: &str) -> Block {
        Block::Code { language: language.map(String::from), text: String::from(text), closed: true }
    }

    /// Code whose fence is still open.
    fn open(language: Option<&str>, text: &str) -> Block {
        Block::Code { language: language.map(String::from), text: String::from(text), closed: false }
    }

    #[test]
    fn test_parse_basic() {
        assert_eq!(parse("# Hello\n\nWorld"), [
            Block::Heading { level: 1, inlines: vec![Inline::Text(String::from("Hello"))] },
            Block::Paragraph(vec![Inline::Text(String::from("World"))]),
        ]);
    }

    #[test]
    fn test_code_block_language() {
        assert_eq!(parse("```rust\nx\n```"), [code(Some("rust"), "x")]);
        assert_eq!(parse("```rust,linenos\nx\n```"), [code(Some("rust"), "x")], "the language is the info string's first word");
        assert_eq!(parse("```\nx\n```"), [code(None, "x")]);
        assert_eq!(parse("    x"), [code(None, "x")]);
    }

    #[test]
    fn wikilinks_stay_literal_text() {
        assert_eq!(parse("[[foo|bar]]"), [Block::Paragraph(vec![Inline::Text(String::from("[[foo|bar]]"))])]);
    }

    #[test]
    fn task_list_markers_are_emitted() {
        let blocks = parse("- [x] done\n- [ ] todo");
        let [Block::List { items, .. }] = &blocks[..] else { panic!("{blocks:?}") };
        assert_eq!(items.iter().map(|i| i.task).collect::<Vec<_>>(), [Some(true), Some(false)]);
    }

    #[test]
    fn table_column_alignments_survive() {
        let blocks = parse("| a | b | c |\n|:--|:-:|--:|\n| 1 | 2 | 3 |");
        let [Block::Table { align, .. }] = &blocks[..] else { panic!("{blocks:?}") };
        assert_eq!(*align, [Align::Left, Align::Center, Align::Right]);
    }

    /// A non-ASCII document parses without splitting a codepoint, and
    /// every word of it survives.
    #[test]
    fn offset_ranges_land_on_char_boundaries() {
        let source = "# Überschrift\n\nEin Absatz mit **fettem** Text — und einem Emoji 🎉.\n\n- Ein Listenpunkt mit `Code`\n";
        let blocks = parse(source);
        assert_eq!(blocks.len(), 3, "{blocks:?}");
        let Block::Heading { inlines, .. } = &blocks[0] else { panic!() };
        assert_eq!(plain(inlines), "Überschrift");
        let Block::Paragraph(inlines) = &blocks[1] else { panic!() };
        assert_eq!(plain(inlines), "Ein Absatz mit fettem Text — und einem Emoji 🎉.");
        let app = show(source);
        assert!(app.exists("Ein Listenpunkt mit Code"));
    }

    // GPUI-Kit's `has_open_code_fence` follows CommonMark's fence rules;
    // craft_ui's parser applies the same rules, seen in where a fence's
    // code ends: a fence that did not close runs to the end, its would-be
    // closer kept as code.

    #[test]
    fn a_closer_must_match_the_opener() {
        // A tilde run does not close a backtick fence, and vice versa.
        assert_eq!(parse("```rust\nx\n~~~\n"), [open(Some("rust"), "x\n~~~\n")]);
        assert_eq!(parse("~~~rust\nx\n```\n"), [open(Some("rust"), "x\n```\n")]);
        // Nor does a shorter run of the right character.
        assert_eq!(parse("````\nx\n```\n"), [open(None, "x\n```\n")]);
        // A longer one does.
        assert_eq!(parse("```\nx\n`````\n"), [code(None, "x")]);
    }

    #[test]
    fn indentation_decides_whether_a_run_is_a_fence_at_all() {
        // Up to three spaces is still a fence, opening or closing.
        assert_eq!(parse("   ```rust\nx\n"), [open(Some("rust"), "x\n")]);
        assert_eq!(parse("```rust\nx\n   ```\n"), [code(Some("rust"), "x")]);
        // Four is an indented code block, so neither opens nor closes one.
        assert_eq!(parse("    ```rust\nx\n"), [code(None, "```rust"), Block::Paragraph(vec![Inline::Text(String::from("x"))])]);
        assert_eq!(parse("```rust\nx\n    ```\n"), [open(Some("rust"), "x\n    ```\n")]);
    }

    #[test]
    fn a_run_that_is_not_at_a_line_start_is_text() {
        assert_eq!(parse("see ```rust for the fence\n"), [Block::Paragraph(vec![Inline::Text(String::from("see ```rust for the fence"))])]);
        assert_eq!(parse("```\nsee ``` inline\n"), [open(None, "see ``` inline\n")]);
    }

    #[test]
    fn only_the_last_fence_can_be_open() {
        let text = Block::Paragraph(vec![Inline::Text(String::from("text"))]);
        assert_eq!(parse("```\na\n```\n\ntext\n\n```\nb\n```\n"), [code(None, "a"), text.clone(), code(None, "b")]);
        assert_eq!(parse("```\na\n```\n\ntext\n\n```\nb\n"), [code(None, "a"), text, open(None, "b\n")]);
        assert!(parse("no code at all\n").iter().all(|b| !matches!(b, Block::Code { .. })));
        assert!(parse("").is_empty());
    }
}

// ------------------------------------------------------------------- style

mod style {
    use super::*;

    fn size(app: &Harness, text: &str) -> f32 { app.computed_style(text).text.size.unwrap() }

    /// Each heading level is a step of the type scale above the next, the
    /// first two 1.2 apart, all above the body.
    #[test]
    fn test_typescale() {
        let app = show("# One\n\n## Two\n\nBody");
        let (h1, h2, body) = (size(&app, "One"), size(&app, "Two"), size(&app, "Body"));
        assert!(h1 > h2 && h2 > body, "{h1} {h2} {body}");
        assert!((h1 / h2 - 1.2).abs() < 0.01, "{h1} / {h2}");
    }

    /// Body text is set looser, relative to its size, than a heading.
    #[test]
    fn test_line_heights() {
        let app = show("# One\n\nBody");
        let ratio = |text: &str| {
            let style = app.computed_style(text);
            match style.text.line_height.unwrap() {
                craft_ui::style::LineHeight::Relative(r) => r,
                craft_ui::style::LineHeight::Px(px) => px / style.text.size.unwrap(),
                other => panic!("{other:?}"),
            }
        };
        assert!(ratio("Body") > ratio("One"), "{} vs {}", ratio("Body"), ratio("One"));
    }
}
