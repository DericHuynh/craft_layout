//! GPUI-Kit's Markdown and syntax-highlighting tests that craft_ui once
//! lacked the behavior for (markdown/mod.rs, code_highlight.rs, parser.rs,
//! selection.rs, style.rs, editor/syntax_highlighter.rs), ported under
//! their GPUI-Kit names: fence languages, partial markup while a document
//! streams in, open fences drawn plain, highlighting's size cap, theme and
//! switch, more languages, footnotes, alerts, one-tilde strikethrough,
//! soft breaks, heading sizes and text selection. See
//! `tests/gpuikit/markdown_a.ledger` and `markdown_b.ledger`.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::highlight::{per_byte, tokens, CodeHighlighting, Language, SyntaxColors, SyntaxTheme, Token, MAX_HIGHLIGHT_BYTES};
use craft_ui::editing::word_range_at;
use craft_ui::markdown::{inlines, parse, parse_with, Alert, Block, Inline, Options, Point, Selection};
use craft_ui::prelude::*;
use craft_ui::render::PaintOp;
use craft_ui::rx::{self, components::*};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

fn text(s: &str) -> Inline { Inline::Text(String::from(s)) }

/// A document following `source` as the host changes it, built by `make`
/// (to set its options), its selection copied out after each change.
fn doc_with(source: HostCell<String>, make: impl Fn(Markdown<'_>) -> Markdown<'_> + 'static) -> (Harness, Rc<RefCell<Selection>>) {
    let seen = Rc::new(RefCell::new(Selection::new()));
    let out = seen.clone();
    let app = Harness::rx(600.0, 800.0, move |cx| {
        let doc = cx.input(source.peek());
        let s = source.clone();
        cx.effect(move |cx| s.get(cx), move |cx, v| cx[doc] = v);
        let selection = cx.input(Selection::new());
        let out = out.clone();
        cx.effect(move |cx| cx[selection].clone(), move |_, v| *out.borrow_mut() = v);
        rx::column().child(make(Markdown::new(doc).selection(selection))).into()
    });
    (app, seen)
}

fn doc(source: HostCell<String>) -> (Harness, Rc<RefCell<Selection>>) { doc_with(source, |m| m) }

fn show(source: &str) -> Harness { doc(HostCell::new(String::from(source))).0 }

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> {
    app.accessibility().into_iter().filter(|node| node.role == role).collect()
}

/// The colors a scene paints its glyphs in, each once.
fn glyph_colors(scene: &craft_ui::render::Scene) -> BTreeSet<[u32; 4]> {
    scene.ops.iter().filter_map(|op| match op {
        PaintOp::Glyphs { color, .. } => Some([color.r, color.g, color.b, color.a].map(f32::to_bits)),
        _ => None,
    }).collect()
}

/// Each glyph run's color, in paint order.
fn run_colors(scene: &craft_ui::render::Scene) -> Vec<Rgba> {
    scene.ops.iter().filter_map(|op| match op { PaintOp::Glyphs { color, .. } => Some(*color), _ => None }).collect()
}

/// Whether the code in `group` is in syntax colors: more colors than its
/// caption's and the code's own plain one.
fn highlighted(app: &Harness, group: craft_ui::app::RoleTarget<'_>) -> bool { glyph_colors(&app.paint_of(group)).len() > 2 }

// ------------------------------------------------------------ markdown/mod.rs

mod fences {
    use super::*;

    /// The language is the info string's first word; a fence that names
    /// none (or says `text`), and indented code, have none, and a fence's
    /// language does not pass to the next block.
    #[test]
    fn a_fence_carries_its_language_without_leaking_it() {
        let languages = |source: &str| parse(source).into_iter().filter_map(|b| match b { Block::Code { language, .. } => Some(language), _ => None }).collect::<Vec<_>>();
        assert_eq!(languages("```rust,ignore\n```\n\n```\nx\n```\n\n```text\ny\n```\n\n    indented"), [Some(String::from("rust")), None, None, None]);
        let app = show("```rust,ignore\nfn main() {}\n```");
        assert_eq!(nodes(&app, Role::Group).into_iter().map(|n| n.name).collect::<Vec<_>>(), ["rust"]);
        assert!(highlighted(&app, Role::Group.labeled("rust")));
    }

    #[test]
    fn an_unclosed_fence_is_drawn_plain() {
        assert_eq!(parse("```rust\nfn main() {\n"), [Block::Code { language: Some(String::from("rust")), text: String::from("fn main() {\n"), closed: false }]);
        let app = show("```rust\nfn main() {\n");
        assert!(!highlighted(&app, Role::Group.labeled("rust")), "a fence still arriving is not highlighted");
        let closed = show("```rust\nfn main() {\n```");
        assert!(highlighted(&closed, Role::Group.labeled("rust")), "a settled block is");
    }

    /// Only the block that is actually open is plain; the settled one
    /// before it keeps its colors.
    #[test]
    fn only_the_open_block_loses_its_language() {
        let app = show("```rust\nfn a() {}\n```\n\nThen:\n\n```python\ndef b():\n");
        assert!(highlighted(&app, Role::Group.labeled("rust")));
        assert!(!highlighted(&app, Role::Group.labeled("python")));
    }

    /// A fence streamed in a piece at a time is plain for every piece
    /// until its closer lands, and in its colors from then on.
    #[test]
    fn a_streamed_fence_highlights_when_it_finishes() {
        let deltas = ["Here you go:\n\n", "```ru", "st\n", "fn main() {\n", "    println!(\"hi\");\n", "}\n", "``", "`\n", "\nDone."];
        let source = HostCell::new(String::new());
        let (mut app, _) = doc(source.clone());
        for (index, delta) in deltas.iter().enumerate() {
            source.update(|s| s.push_str(delta));
            app.advance(16.0);
            let groups = nodes(&app, Role::Group);
            if index < 1 {
                assert!(groups.is_empty(), "no code block yet");
                continue;
            }
            assert_eq!(groups.len(), 1, "after delta {index}");
            let colored = highlighted(&app, Role::Group.labeled(&groups[0].name));
            assert_eq!(colored, index >= 7, "after delta {index}: {:?}", source.peek());
        }
    }
}

mod streaming {
    use super::*;

    fn partial() -> Options { Options { close_partial: true, ..Options::default() } }

    /// Mid-stream `**bold` has no closer yet: it shows bold already, not
    /// as asterisks that turn bold a piece later.
    #[test]
    fn partial_emphasis_renders_as_emphasis() {
        assert_eq!(parse_with("A **partially written", partial()), [Block::Paragraph(vec![text("A "), Inline::Strong(vec![text("partially written")])])]);
        assert_eq!(parse_with("an *open `code", partial()), [Block::Paragraph(vec![text("an "), Inline::Emphasis(vec![text("open "), Inline::Code(String::from("code"))])])]);
        let app = show("A **partially written");
        assert_eq!(app.texts(), ["A partially written"]);
    }

    /// A link whose address has not all arrived is its words, not a link
    /// to a placeholder.
    #[test]
    fn a_partial_link_is_not_a_link_yet() {
        assert_eq!(parse_with("See [the docs](htt", partial()), [Block::Paragraph(vec![text("See the docs")])]);
        let app = show("See [the docs](htt");
        assert_eq!(app.texts(), ["See the docs"]);
        assert!(nodes(&app, Role::Link).is_empty(), "an incomplete address became a link");
    }

    #[test]
    fn a_complete_document_parses_the_same_either_way() {
        let source = "# Title\n\nA **bold** word, `code`, and a [link](https://example.com).\n";
        assert_eq!(parse_with(source, partial()), parse(source));
        let on = show(source);
        let off = doc_with(HostCell::new(String::from(source)), |m| m.close_partial(false)).0;
        assert_eq!(on.texts(), off.texts());
        assert_eq!(nodes(&on, Role::Link).len(), 1);
    }

    /// Closing is on by default and can be turned off; it touches only
    /// the document's last block.
    #[test]
    fn preprocessing_can_be_turned_off() {
        assert_eq!(parse("A **partially written"), [Block::Paragraph(vec![text("A **partially written")])]);
        let off = doc_with(HostCell::new(String::from("A **partially written")), |m| m.close_partial(false)).0;
        assert_eq!(off.texts(), ["A **partially written"]);
        assert_eq!(parse_with("**not last\n\nlast", partial())[0], Block::Paragraph(vec![text("**not last")]), "a finished block keeps its marks as text");
    }
}

/// A drag from the middle of one block's words to the middle of
/// another's.
fn drag_across(app: &mut Harness, from: &str, to: &str) {
    let to = app.bounds(to).center();
    app.drag(from, to);
}

mod selection_keeping {
    use super::*;

    #[test]
    fn append_keeps_the_selection() {
        let source = HostCell::new(String::from("First block\n\nSecond block"));
        let (mut app, selection) = doc(source.clone());
        drag_across(&mut app, "First block", "Second block");
        let before = selection.borrow().range().expect("the drag selected");
        source.update(|s| s.push_str("\n\nThird block"));
        app.advance(16.0);
        assert!(app.exists("Third block"));
        assert_eq!(selection.borrow().range(), Some(before), "append dropped the selection");
    }

    /// A document's selection is what the host's copy takes: the view has
    /// no focus, but the latest selection in the window answers a copy.
    #[test]
    fn copy_takes_the_selected_text() {
        let source = HostCell::new(String::from("First block\n\nSecond block"));
        let (mut app, selection) = doc(source.clone());
        assert_eq!(craft_ui::editing::copy_text(), None, "nothing selected, nothing to copy");
        drag_across(&mut app, "First block", "Second block");
        let selected = selection.borrow().text().map(String::from).expect("the drag selected");
        assert_eq!(craft_ui::editing::copy_text(), Some(selected));
        source.set(String::from("Something else"));
        app.advance(16.0);
        assert_eq!(craft_ui::editing::copy_text(), None, "a cleared selection gives nothing");
    }

    #[test]
    fn set_source_drops_the_selection() {
        let source = HostCell::new(String::from("First block\n\nSecond block"));
        let (mut app, selection) = doc(source.clone());
        drag_across(&mut app, "First block", "Second block");
        assert!(!selection.borrow().is_empty());
        source.set(String::from("Something else"));
        app.advance(16.0);
        assert!(selection.borrow().is_empty(), "the selection survived a source it no longer indexes");
    }
}

// ------------------------------------------------------ markdown/code_highlight.rs

mod code_highlight {
    use super::*;

    #[test]
    fn oversized_blocks_render_plain() {
        let text = "// x\n".repeat(MAX_HIGHLIGHT_BYTES / 5 + 1);
        assert!(text.len() > MAX_HIGHLIGHT_BYTES);
        assert!(tokens(Language::Rust, &text).is_empty());
        assert!(!tokens(Language::Rust, "// x\n").is_empty());
    }

    /// The app's colors follow the theme the block is drawn in; pinned
    /// colors are the same on any.
    #[test]
    fn theme_follows_the_block_background_unless_pinned() {
        let (light, dark) = (Theme::light(), Theme::dark());
        assert_ne!(SyntaxColors::app().resolved(&light), SyntaxColors::app().resolved(&dark));
        let pinned = SyntaxColors::app().resolved(&dark);
        assert_eq!(pinned.resolved(&light), pinned, "pinned colors do not follow the theme");

        let mut app = show("```rust\nfn main() {}\n```");
        // The token's colors: the code between them is in the text's own.
        let paint = |app: &Harness, theme: Theme| {
            let plain = theme.color(craft_ui::theme::ColorToken::Foreground);
            env::set(env::Theme, theme.into());
            run_colors(&app.paint_of("fn main() {}")).into_iter().filter(|c| *c != plain).collect::<Vec<_>>()
        };
        let (follow_light, follow_dark) = (paint(&app, Theme::light()), paint(&app, Theme::dark()));
        assert_eq!(follow_light.len(), 2, "fn and main: {follow_light:?}");
        assert_ne!(follow_light, follow_dark, "following the app, the colors change with its theme");
        env::set(CodeHighlighting, SyntaxTheme::Pinned(pinned));
        app.advance(16.0);
        let (pinned_light, pinned_dark) = (paint(&app, Theme::light()), paint(&app, Theme::dark()));
        env::set(env::Theme, Theme::light().into());
        env::set(CodeHighlighting, SyntaxTheme::FollowApp);
        assert_eq!(pinned_light, pinned_dark, "pinned, they do not");
        assert_eq!(pinned_dark, follow_dark, "pinned to the dark theme's");
    }

    /// Highlighting is on unless the app turns it off (a tokenizer, it
    /// costs nothing to have); every way of not having it draws plain.
    #[test]
    fn highlighting_is_opt_in_per_app() {
        let rust = "```rust\nfn main() {\n    println!(\"hello\");\n}\n```";
        let mut app = show(rust);
        assert!(highlighted(&app, Role::Group.labeled("rust")), "on by default");
        env::set(CodeHighlighting, SyntaxTheme::Off);
        app.advance(16.0);
        assert!(!highlighted(&app, Role::Group.labeled("rust")), "turned off");
        env::set(CodeHighlighting, SyntaxTheme::Pinned(SyntaxColors::app().resolved(&Theme::dark())));
        app.advance(16.0);
        assert!(highlighted(&app, Role::Group.labeled("rust")), "pinned");
        env::set(CodeHighlighting, SyntaxTheme::FollowApp);
        let bare = show("```\nfn main() {}\n```");
        assert_eq!(glyph_colors(&bare.paint_of("fn main() {}")).len(), 1, "a bare fence has no language to highlight with");
        let unknown = show("```not-a-language\nfn main() {}\n```");
        assert!(!highlighted(&unknown, Role::Group.labeled("not-a-language")));
    }

    #[test]
    fn common_fence_labels_resolve() {
        for name in ["rust", "rs", "python", "js", "JS", "json", "yaml", "yml", "html", "css", "c", "cpp", "go", "golang", "ruby", "bash", "sh", "shell", "zsh", "sql", "xml", "markdown", "java", "php"] {
            assert_ne!(Language::from_name(name), Language::Plain, "{name}");
        }
        // Each colors something of its own.
        for (language, code, word) in [
            (Language::Yaml, "on: true # yes", "# yes"), (Language::Html, "<div class=\"a\"><!-- c --></div>", "div"),
            (Language::Css, "a { color: red; } /* c */", "/* c */"), (Language::C, "int main(void) { return 0; }", "int"),
            (Language::Cpp, "namespace a { class B {}; }", "namespace"), (Language::Go, "func main() {}", "func"),
            (Language::Ruby, "def a; end # c", "def"), (Language::Sql, "SELECT a FROM t -- c", "SELECT"),
            (Language::Xml, "<a b=\"c\"/>", "\"c\""), (Language::Markdown, "use `code` here", "`code`"),
            (Language::Java, "public class A {}", "public"), (Language::Php, "<?php echo $a; ?>", "echo"),
            (Language::ObjectiveC, "@interface A : NSObject", "interface"),
        ] {
            let found = tokens(language, code).into_iter().any(|(range, _)| &code[range] == word);
            assert!(found, "{language:?} colors {word:?} in {code:?}: {:?}", tokens(language, code));
        }
    }

    #[test]
    fn leading_word_only() {
        for info in ["rust", "rust,ignore", "rust no_run", "  rust  ", "rust,linenos=1"] {
            let blocks = parse(&format!("```{info}\nx\n```"));
            assert!(matches!(&blocks[..], [Block::Code { language: Some(l), .. }] if l == "rust"), "{info:?}: {blocks:?}");
        }
    }

    #[test]
    fn aliases_map_to_one_grammar() {
        assert_eq!(Language::from_name("golang"), Language::from_name("go"));
        assert_eq!(Language::from_name("golang"), Language::Go);
        assert_eq!(Language::from_name("yml"), Language::Yaml);
        assert_eq!(Language::from_name("jsonc"), Language::Json);
        assert_eq!(Language::from_name("objc"), Language::ObjectiveC);
        for shell in ["sh", "bash", "zsh", "shell", "console"] {
            assert_eq!(Language::from_name(shell), Language::Shell, "{shell}");
        }
    }
}

// ------------------------------------------------------------ markdown/parser.rs

mod parser {
    use super::*;

    /// GitHub's five are on (tables, footnotes, strikethrough, task lists,
    /// alerts); the rest leave their marks as text.
    #[test]
    fn default_options_are_exactly_the_gfm_five() {
        assert!(matches!(&parse("| a |\n|---|\n| 1 |")[..], [Block::Table { .. }]));
        assert_eq!(parse("Text[^1].\n\n[^1]: The note."), [
            Block::Paragraph(vec![text("Text"), Inline::FootnoteRef(String::from("1")), text(".")]),
            Block::Footnote { label: String::from("1"), blocks: vec![Block::Paragraph(vec![text("The note.")])] },
        ]);
        assert_eq!(parse("an [^undefined] reference"), [Block::Paragraph(vec![text("an [^undefined] reference")])], "only a defined footnote is referenced");
        assert_eq!(inlines("~~gone~~"), [Inline::Strike(vec![text("gone")])]);
        assert!(matches!(&parse("- [x] done")[..], [Block::List { items, .. }] if items[0].task == Some(true)));
        assert!(matches!(&parse("> [!TIP]\n> Try it.")[..], [Block::Quote { alert: Some(Alert::Tip), .. }]));

        let literal = |source: &str| assert_eq!(parse(source), [Block::Paragraph(vec![text(source)])], "{source:?}");
        literal("\"quoted\" -- and...");
        literal("$x$ and $$y$$");
        literal("x^2^");
        literal("[[wiki|link]]");
        assert_eq!(parse("# Head {#id}"), [Block::Heading { level: 1, inlines: vec![text("Head {#id}")] }]);
        assert_eq!(parse("term\n: definition"), [Block::Paragraph(vec![text("term : definition")])]);
        assert_eq!(parse("---\ntitle: x\n---")[0], Block::Rule, "no metadata block");
    }

    /// One tilde strikes as two do; subscript is not parsed.
    #[test]
    fn single_tilde_is_strikethrough_not_subscript() {
        assert_eq!(inlines("~struck~"), [Inline::Strike(vec![text("struck")])]);
        assert_eq!(inlines("~one~ and ~~two~~"), [Inline::Strike(vec![text("one")]), text(" and "), Inline::Strike(vec![text("two")])]);
        assert_eq!(inlines("~a~~"), [text("~a~~")], "a closer as long as its opener");
        assert_eq!(inlines("~~~three~~~"), [text("~~~three~~~")]);
    }

    #[test]
    fn gfm_alerts_reach_block_quote_kind() {
        assert_eq!(parse("> [!NOTE]\n> Something worth knowing."), [Block::Quote { alert: Some(Alert::Note), blocks: vec![Block::Paragraph(vec![text("Something worth knowing.")])] }]);
        assert_eq!(parse("> [!warning]\n> Careful."), [Block::Quote { alert: Some(Alert::Warning), blocks: vec![Block::Paragraph(vec![text("Careful.")])] }]);
        assert!(matches!(&parse("> plain")[..], [Block::Quote { alert: None, .. }]));
        // Its own look: named by its kind, titled, its border in its color.
        let app = show("> [!NOTE]\n> Something worth knowing.\n\n> A plain quote.");
        let groups: Vec<String> = nodes(&app, Role::Group).into_iter().map(|n| n.name).collect();
        assert_eq!(groups, ["Note", ""]);
        assert!(app.exists("Note"));
        let title = run_colors(&app.paint_of("Note"));
        let body = run_colors(&app.paint_of("A plain quote."));
        assert_ne!(title, body, "the title is in the alert's color");
    }

    /// Whether `source` ends in a fence still open.
    fn has_open_code_fence(source: &str) -> bool { parse(source).iter().any(|b| matches!(b, Block::Code { closed: false, .. })) }

    /// A fence arriving a piece at a time reads as open for every prefix
    /// from its third backtick until its closer's third.
    #[test]
    fn a_streamed_fence_reads_as_open_until_its_closer_arrives() {
        let full = "Here you go:\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n\nDone.";
        let opener_at = full.find("```rust").unwrap();
        let closer_at = full.find("\n```\n\nDone").unwrap() + 1;
        for end in 0..full.len() {
            if !full.is_char_boundary(end) { continue; }
            let prefix = &full[..end];
            let (opened, closed) = (end >= opener_at + 3, end >= closer_at + 3);
            assert_eq!(has_open_code_fence(prefix), opened && !closed, "prefix of {end} bytes: {prefix:?}");
        }
    }
}

// ------------------------------------------------------------ markdown/selection.rs

mod selection {
    use super::*;

    fn pos(run: usize, offset: usize) -> Point { Point::new(run, offset) }

    #[test]
    fn a_drag_that_never_moved_is_not_a_selection() {
        let mut selection = Selection::new();
        selection.begin(pos(0, 4));
        assert!(selection.is_empty());
        assert!(selection.range().is_none());
        // In a document: a press that does not move selects nothing.
        let (mut app, seen) = doc(HostCell::new(String::from("Alpha beta")));
        app.click("Alpha beta");
        assert!(seen.borrow().is_empty());
        assert_eq!(seen.borrow().text(), None);
    }

    #[test]
    fn range_normalizes_backwards_drags() {
        let mut selection = Selection::new();
        selection.begin(pos(2, 10));
        selection.extend(pos(0, 3));
        assert_eq!(selection.range(), Some((pos(0, 3), pos(2, 10))));
    }

    #[test]
    fn range_in_run_covers_middle_runs_fully_and_ends_partially() {
        let mut selection = Selection::new();
        selection.begin(pos(0, 3));
        selection.extend(pos(2, 5));
        assert_eq!(selection.range_in_run(0, 10), Some(3..10));
        assert_eq!(selection.range_in_run(1, 7), Some(0..7));
        assert_eq!(selection.range_in_run(2, 10), Some(0..5));
        assert_eq!(selection.range_in_run(3, 10), None);
    }

    /// A head past its run's end (text shrank under the selection) clamps.
    #[test]
    fn range_in_run_clamps_to_run_length() {
        let mut selection = Selection::new();
        selection.begin(pos(0, 8));
        selection.extend(pos(0, 20));
        assert_eq!(selection.range_in_run(0, 10), Some(8..10));
        assert_eq!(selection.range_in_run(0, 4), None);
    }

    #[test]
    fn selected_text_joins_runs_in_document_order() {
        let mut selection = Selection::new();
        selection.begin(pos(0, 6));
        selection.extend(pos(2, 5));
        assert_eq!(selection.selected_text([(0, "alpha beta"), (1, "gamma"), (2, "delta epsilon")]).as_deref(), Some("beta\ngamma\ndelta"));

        // In a document: a drag from the first block's words to the third's
        // selects across all three, marked behind their words.
        let (mut app, seen) = doc(HostCell::new(String::from("alpha beta\n\n# gamma\n\n- delta epsilon")));
        let fills = |app: &Harness| app.paint().ops.iter().filter(|op| matches!(op, PaintOp::Quad { background: Some(_), .. })).count();
        let before = fills(&app);
        drag_across(&mut app, "alpha beta", "delta epsilon");
        let seen = seen.borrow();
        let (start, end) = seen.range().expect("the drag selected");
        assert_eq!((start.run, end.run), (0, 2));
        let text = seen.text().expect("the selected text");
        let lines: Vec<&str> = text.split('\n').collect();
        assert_eq!(lines.len(), 3, "{text:?}");
        assert!("alpha beta".ends_with(lines[0]) && !lines[0].is_empty(), "{text:?}");
        assert_eq!(lines[1], "gamma");
        assert!("delta epsilon".starts_with(lines[2]) && !lines[2].is_empty(), "{text:?}");
        drop(seen);
        assert!(fills(&app) >= before + 3, "each selected run is marked: {} against {before}", fills(&app));
    }

    /// A run that is not there (not drawn) adds nothing.
    #[test]
    fn selected_text_survives_a_run_that_did_not_paint() {
        let mut selection = Selection::new();
        selection.begin(pos(0, 0));
        selection.extend(pos(2, 5));
        assert_eq!(selection.selected_text([(0, "first"), (2, "third")]).as_deref(), Some("first\nthird"));
    }

    #[test]
    fn selected_text_clamps_offsets_to_char_boundaries() {
        let mut selection = Selection::new();
        // "é" is two bytes (1..3); an offset of 2 splits it.
        selection.begin(pos(0, 2));
        selection.extend(pos(0, 5));
        assert_eq!(selection.selected_text([(0, "héllo")]).as_deref(), Some("éll"));
    }

    /// The word a double click selects (the kit's text fields' word, as
    /// `editing::word_range_at` finds it: a place at a word's end is in
    /// it, a place between words selects nothing), in a document too.
    #[test]
    fn double_click_word_ranges() {
        assert_eq!(word_range_at("alpha beta", 1), 0..5);
        assert_eq!(word_range_at("alpha beta", 7), 6..10);
        assert_eq!(word_range_at("alpha  beta", 6), 6..6, "between words, nothing");
        assert_eq!(word_range_at("héllo wörld", 2), 0..6);
        let mut selection = Selection::new();
        selection.select_in_run(1, word_range_at("alpha beta", 7));
        assert_eq!(selection.selected_text([(0, "x"), (1, "alpha beta")]).as_deref(), Some("beta"));

        let (mut app, seen) = doc(HostCell::new(String::from("Wonderful\n\nsecond block")));
        app.click("Wonderful");
        assert!(seen.borrow().is_empty(), "one click selects nothing");
        app.click("Wonderful");
        assert_eq!(seen.borrow().text(), Some("Wonderful"), "a double click selects the word");
        app.click("Wonderful");
        assert_eq!(seen.borrow().text(), Some("Wonderful"), "a triple click the block's text");
        app.advance(1000.0);
        app.click("second block");
        assert!(seen.borrow().is_empty(), "a click later is one click");
    }

    #[test]
    fn clearing_forgets_everything() {
        let mut selection = Selection::new();
        selection.begin(pos(0, 0));
        selection.extend(pos(1, 4));
        assert!(!selection.is_empty());
        selection.clear();
        assert!(selection.is_empty());
        assert!(selection.selected_text([(0, "alpha"), (1, "beta")]).is_none());
    }
}

// ------------------------------------------------------------ markdown/style.rs

mod style {
    use super::*;

    /// A line break inside a paragraph is a space unless the document
    /// asks for it to break the line.
    #[test]
    fn test_soft_break_option_defaults_off() {
        assert_eq!(Options::default().soft_break_as_hard_break, false);
        assert_eq!(parse("one\ntwo"), [Block::Paragraph(vec![text("one two")])]);
        assert_eq!(parse_with("one\ntwo", Options { soft_break_as_hard_break: true, ..Options::default() }), [Block::Paragraph(vec![text("one"), Inline::Break, text("two")])]);
        assert_eq!(show("one\ntwo").texts(), ["one two"]);
        let hard = doc_with(HostCell::new(String::from("one\ntwo")), |m| m.soft_break_as_hard_break(true)).0;
        assert_eq!(hard.texts(), ["one\ntwo"]);
    }

    /// H4 is a step of the type scale above the body; H5 and H6 are the
    /// body's size (set apart by weight).
    #[test]
    fn test_heading_sizes() {
        let app = show("### Three\n\n#### Four\n\n##### Five\n\n###### Six\n\nBody");
        let size = |text: &str| app.computed_style(text).text.size.unwrap();
        let (h3, h4, h5, h6, body) = (size("Three"), size("Four"), size("Five"), size("Six"), size("Body"));
        assert!(h3 > h4 && h4 > body, "{h3} {h4} {body}");
        assert!(h4 / body <= 1.25 + 0.01, "one step: {h4} / {body}");
        assert_eq!(h5, body);
        assert_eq!(h6, body);
    }
}

// ------------------------------------------------------------ editor/syntax_highlighter.rs

mod syntax_highlighter {
    use super::*;

    /// Each fixture's lines color as one pass over the whole block does:
    /// what a multi-line comment or string covers on every line, and code
    /// again after it. Rust's block comments nest.
    #[test]
    fn line_by_line_matches_the_stateless_block_pass() {
        let check = |language: Language, text: &str, expect: &[(&str, Option<Token>)]| {
            let bytes = per_byte(language, text);
            for (at, token) in expect {
                assert_eq!(bytes[text.find(at).unwrap()], *token, "{language:?} {text:?} at {at:?}");
            }
        };
        check(Language::JavaScript, "const before = 1;\n/* comment\nstill comment */\nfunction after() {}\n", &[("still", Some(Token::Comment)), ("function", Some(Token::Keyword))]);
        check(Language::Rust, "fn before() {}\n/* a /* b */\nstill commented */ fn after() {}\n", &[("still", Some(Token::Comment)), ("*/ fn", Some(Token::Comment)), ("fn after", Some(Token::Keyword))]);
        check(Language::Rust, "fn main() {\n    let s = r#\"a raw\nstring across lines\"#;\n    let n = 1;\n}\n", &[("string across", Some(Token::String)), ("let n", Some(Token::Keyword))]);
        check(Language::Python, "x = 1\ndoc = '''a triple\nquoted string'''\ny = 2\n", &[("quoted", Some(Token::String)), ("y", None)]);
        check(Language::Rust, "// just a line comment\nfn after() {}\n", &[("fn", Some(Token::Keyword))]);
        check(Language::C, "int before = 1;\nint after = 2;\n", &[("int before", Some(Token::Keyword)), ("int after", Some(Token::Keyword)), ("2", Some(Token::Number))]);
    }
}

mod code_editor_highlighting {
    //! The code editor's colors take the one highlighting path Markdown's
    //! code blocks take (`highlight::styled` under `CodeHighlighting`).
    use super::*;
    use craft_ui::rx::components::highlighted as highlighted_code;

    fn editor(code: &'static str) -> Harness {
        Harness::rx(600.0, 300.0, move |cx| {
            let value = cx.input(String::from(code));
            rx::column().child(CodeEditor::new(value).language(Language::Rust).rows(4)).into()
        })
    }

    /// `highlighted` is `styled` in the app's colors; the editor follows
    /// `CodeHighlighting`, so turning it off draws its code plain.
    #[test]
    fn the_editor_highlights_as_code_blocks_do() {
        let code = "fn main() { let s = \"x\"; }";
        assert_eq!(highlighted_code(Language::Rust, code), craft_ui::highlight::styled(Language::Rust, code, &SyntaxColors::app()));
        let mut app = editor(code);
        assert!(glyph_colors(&app.paint_of(code)).len() > 1, "in syntax colors by default");
        // Turned off for the window: the code is drawn plain at once, and
        // in its colors again when turned back on.
        env::set(CodeHighlighting, SyntaxTheme::Off);
        app.advance(16.0);
        let plain = glyph_colors(&app.paint_of(code)).len();
        env::set(CodeHighlighting, SyntaxTheme::FollowApp);
        app.advance(16.0);
        assert!(glyph_colors(&app.paint_of(code)).len() > 1, "in syntax colors again");
        assert_eq!(plain, 1, "plain when highlighting is off");
        let provided = Harness::rx(600.0, 300.0, move |cx| {
            let value = cx.input(String::from(code));
            env::provide(CodeHighlighting, SyntaxTheme::Off, move |_| rx::column().child(CodeEditor::new(value).language(Language::Rust).rows(4)))
        });
        assert_eq!(glyph_colors(&provided.paint_of(code)).len(), 1, "a subtree's own value too");
    }
}

#[test]
fn long_press_selects_markdown_and_its_handles_extend_to_another_paragraph() {
    use craft_ui::input::{Host, Input};

    let (mut app, seen) = doc(HostCell::new(String::from("**Hello** world.\n\nNext paragraph.")));
    let text = app.bounds("Hello world.");
    let (x, y) = (text.x + 4.0, text.y + text.height / 2.0);
    app.send(Input::parse(&format!("long-press:{x},{y}")).unwrap()).unwrap();
    assert_eq!(seen.borrow().text(), Some("Hello"));
    assert!(app.exists("@Selection start") && app.exists("@Selection end"));
    assert!(app.exists("@Copy") && !app.exists("@Paste"));
    let end = app.bounds("@Selection end");
    let next = app.bounds("Next paragraph.");
    let (dx, dy) = (next.right() - end.x, next.y - text.y);
    app.send(Input::parse(&format!("touch-drag:@Selection end:{dx},{dy}")).unwrap()).unwrap();
    assert_eq!(seen.borrow().text(), Some("Hello world.\nNext paragraph."));
    let _ = craft_ui::platform::take_clipboard_requests();
    app.send(Input::parse("tap:@Copy").unwrap()).unwrap();
    assert_eq!(craft_ui::platform::take_clipboard_requests(), vec![String::from("Hello world.\nNext paragraph.")]);
}

#[test]
fn a_markdown_link_taps_to_open_and_holds_to_select() {
    use craft_ui::input::{Host, Input};

    let visited = Rc::new(RefCell::new(Vec::new()));
    let report = visited.clone();
    let (mut app, selection) = doc_with(HostCell::new(String::from("[Documentation](https://example.com)")), move |doc| {
        let report = report.clone();
        doc.on_link(move |_, url| report.borrow_mut().push(String::from(url)))
    });
    app.send(Input::parse("long-press:@Documentation").unwrap()).unwrap();
    assert_eq!(selection.borrow().text(), Some("Documentation"));
    assert!(visited.borrow().is_empty());
    app.send(Input::parse("tap:@Documentation").unwrap()).unwrap();
    assert_eq!(*visited.borrow(), ["https://example.com"]);
}
