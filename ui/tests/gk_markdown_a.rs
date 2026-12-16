//! GPUI-Kit's Markdown view tests (markdown/mod.rs), ported: the same names
//! and the same user-visible behavior, driven through craft_ui's headless
//! window. See `tests/gpuikit/markdown_a.ledger` for the ones that do not
//! apply here or that craft_ui lacks.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*, HostCell};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Measured, Left, Right, Mine }
impl Names<kind::Id> for Ids {}

/// Narrow enough that every sample text below has to wrap.
const WIDTH: f32 = 240.0;

/// Long enough to take several lines at that width, and exactly one line
/// if whatever contains it refuses to wrap.
const LONG: &str = "This one is deliberately long enough that it has to wrap onto several lines inside a narrow container.";

/// One of every kind of block: heading, paragraph, quote, list item, code.
const EVERY_RUN_KIND: &str = "# Title\n\nA paragraph.\n\n> A quote.\n\n- An item\n\n```\nlet x = 1;\n```\n";

/// `source` in a [`WIDTH`]-wide container.
fn doc(source: &str) -> Harness {
    let source = String::from(source);
    Harness::rx(800.0, 2000.0, move |cx| {
        let s = cx.input(source.clone());
        rx::column().child(rx::div().w(craft_ui::style::px(WIDTH)).id(Ids::Measured).child(Markdown::new(s))).into()
    })
}

/// A document following `source`, as the host changes it.
fn streamed(source: HostCell<String>) -> Harness {
    Harness::rx(800.0, 2000.0, move |cx| {
        let doc = cx.input(source.peek());
        let s = source.clone();
        cx.effect(move |cx| s.get(cx), move |cx, v| cx[doc] = v);
        rx::column().child(Markdown::new(doc)).into()
    })
}

/// How tall `source` lays out at [`WIDTH`].
fn height(source: &str) -> f32 { doc(source).bounds(Ids::Measured).height }

/// The height of one line of body text.
fn line() -> f32 { height("x") }

/// A list item's text column is narrower than a paragraph's by the marker
/// and the gap (and the indent, nested), so it may take a couple of lines
/// more than the same text as a paragraph.
#[track_caller]
fn assert_wrapped_like_a_paragraph(item: f32, paragraph: f32, line: f32) {
    assert!(paragraph > line, "the baseline paragraph did not wrap ({paragraph}), so this measures nothing");
    assert!(item > line, "the text stayed on one line ({item}) instead of wrapping");
    assert!(item <= paragraph + line * 2.0, "{item} is much taller than the same text as a paragraph ({paragraph})");
}

fn ancestors<'a>(nodes: &'a [A11yNode], node: &A11yNode) -> Vec<&'a A11yNode> {
    let mut out = Vec::new();
    let mut at = node.parent;
    while let Some(id) = at {
        let Some(n) = nodes.iter().find(|n| n.id == id) else { break };
        out.push(n);
        at = n.parent;
    }
    out
}

/// What a reader sees in front of an item: its number or bullet, or its
/// task box (checked or not).
fn marker(item: &A11yNode) -> String {
    match item.checked {
        Some(true) => String::from("☑"),
        Some(false) => String::from("☐"),
        None => item.name.split(' ').next().unwrap_or("").to_string(),
    }
}

/// The rows of `source`'s lists, as `(marker, depth, text)` in document
/// order: each block of text in an item is a row; the item's first draws
/// its marker, the rest none.
fn list_rows(source: &str) -> Vec<(String, usize, String)> {
    let nodes = doc(source).accessibility();
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for node in nodes.iter().filter(|n| n.role == Role::Text) {
        let items: Vec<&A11yNode> = ancestors(&nodes, node).into_iter().filter(|n| n.role == Role::ListItem).collect();
        let Some(item) = items.first() else { continue };
        let marker = if seen.insert(item.id) { marker(item) } else { String::new() };
        rows.push((marker, items.len() - 1, node.name.clone()));
    }
    rows
}

fn row(marker: &str, depth: usize, text: &str) -> (String, usize, String) { (marker.to_string(), depth, text.to_string()) }

/// Each text block of `source` and the role of what holds it: `ListItem`
/// for an item's first block, else the block's own role (`Text`).
fn run_roles(source: &str) -> Vec<Role> {
    let nodes = doc(source).accessibility();
    let mut seen = HashSet::new();
    nodes.iter().filter(|n| n.role == Role::Text).map(|node| {
        match ancestors(&nodes, node).into_iter().find(|n| n.role == Role::ListItem) {
            Some(item) if seen.insert(item.id) => Role::ListItem,
            _ => Role::Text,
        }
    }).collect()
}

/// A nested document and the same items un-indented lay out to the same
/// height: nesting changes a row's indent, never whether it exists.
#[track_caller]
fn assert_same_row_count(nested: &str, flat: &str) {
    let (n, f) = (height(nested), height(flat));
    assert_eq!(n, f, "{nested:?} laid out to {n}, but the same items flat ({flat:?}) came to {f}");
}

#[track_caller]
fn assert_loose_matches_tight(loose: &str, tight: &str) {
    let (l, t) = (list_rows(loose), list_rows(tight));
    assert!(!t.is_empty(), "{tight:?} emitted no rows at all, so this measures nothing");
    assert_eq!(l, t, "{loose:?} emitted {l:?}, but the same items tight ({tight:?}) emitted {t:?}");
}

/// The language each code block names to assistive technology (its
/// group's name), in document order.
fn code_languages(source: &str) -> Vec<Option<String>> {
    doc(source).accessibility().into_iter().filter(|n| n.role == Role::Group).map(|n| (!n.name.is_empty()).then_some(n.name)).collect()
}

/// What the document reads as: its texts, joined.
fn rendered_text(app: &Harness) -> String {
    app.accessibility().into_iter().filter(|n| n.role == Role::Text || matches!(n.role, Role::Heading(_))).map(|n| n.name).collect::<Vec<_>>().join("\n")
}

/// A document whose first paragraph holds an image the app has no picture
/// for, so each build of that paragraph asks for it once: the count of
/// asks is the count of times the paragraph was built.
fn counted(source: HostCell<String>) -> (Harness, Rc<Cell<u32>>) {
    let builds = Rc::new(Cell::new(0));
    let b = builds.clone();
    let app = Harness::rx(800.0, 600.0, move |cx| {
        let doc = cx.input(source.peek());
        let s = source.clone();
        cx.effect(move |cx| s.get(cx), move |cx, v| cx[doc] = v);
        let b = b.clone();
        rx::column().child(Markdown::new(doc).images(move |_| { b.set(b.get() + 1); None })).into()
    });
    (app, builds)
}

// ------------------------------------------------------------- code fences

mod fences {
    use super::*;

    #[test]
    fn a_closed_fence_keeps_its_language() {
        assert_eq!(code_languages("```rust\nfn main() {}\n```\n"), [Some(String::from("rust"))]);
    }

    /// An open `**bold` after a settled fence does not touch the fence.
    #[test]
    fn an_open_inline_marker_does_not_disturb_a_settled_fence() {
        let app = doc("```rust\nfn a() {}\n```\n\n**bold");
        let groups: Vec<String> = app.accessibility().into_iter().filter(|n| n.role == Role::Group).map(|n| n.name).collect();
        assert_eq!(groups, ["rust"], "the block closed; what happens after it is not its business");
        assert!(app.exists("fn a() {}"));
    }
}

// ------------------------------------------------------------- documents

mod documents {
    use super::*;

    fn ids(app: &Harness) -> Vec<u64> { app.accessibility().into_iter().map(|n| n.id).collect() }

    /// Two documents in one window: every node of each is its own.
    #[test]
    fn two_documents_in_one_frame_get_disjoint_run_ids() {
        let app = Harness::rx(800.0, 1200.0, |cx| {
            let a = cx.input(String::from(EVERY_RUN_KIND));
            let b = cx.input(String::from(EVERY_RUN_KIND));
            rx::column().child(Markdown::new(a)).child(Markdown::new(b)).into()
        });
        let one = ids(&doc(EVERY_RUN_KIND)).len();
        let all = ids(&app);
        assert_eq!(all.len(), one * 2, "each document's nodes, twice over");
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "colliding ids: {all:?}");
        assert_eq!(app.accessibility().into_iter().filter(|n| n.name == "Title").count(), 2);
    }

    /// Redrawing an unchanged document keeps its nodes' ids.
    #[test]
    fn a_document_keeps_its_run_ids_across_frames() {
        let source = HostCell::new(String::from(EVERY_RUN_KIND));
        let mut app = streamed(source.clone());
        let first = ids(&app);
        source.set(String::from(EVERY_RUN_KIND));
        app.advance(16.0);
        app.resize(700.0, 2000.0);
        app.advance(16.0);
        assert!(!first.is_empty());
        assert_eq!(ids(&app), first);
    }

    /// Two views of one document, each with its own id: their nodes are
    /// apart, and each is found under its own id.
    #[test]
    fn an_explicit_id_separates_two_elements_over_one_entity() {
        let mut app = Harness::rx(800.0, 1200.0, |cx| {
            let a = cx.input(String::from(EVERY_RUN_KIND));
            rx::column().child(Markdown::new(a).id(Ids::Left)).child(Markdown::new(a).id(Ids::Right)).into()
        });
        let all = ids(&app);
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "colliding ids: {all:?}");
        assert!(app.within(Ids::Left).exists("A paragraph."));
        assert!(app.within(Ids::Right).exists("A paragraph."));
        assert!(app.bounds(Ids::Left).y < app.bounds(Ids::Right).y, "two documents, two places");
    }

    /// An id given to the document names its element.
    #[test]
    fn the_default_document_id_follows_the_entity() {
        let mut app = Harness::rx(400.0, 300.0, |cx| {
            let a = cx.input(String::from("Hello."));
            rx::column().child(Markdown::new(a).id(Ids::Mine)).into()
        });
        assert!(app.exists(Ids::Mine));
        assert!(app.within(Ids::Mine).exists("Hello."));
    }

    #[test]
    fn every_run_kind_reports_a_role_and_its_text() {
        let app = doc(EVERY_RUN_KIND);
        let nodes = app.accessibility();
        let reported: Vec<(Role, String)> = nodes.iter().filter(|n| n.parent.is_none()).map(|n| {
            let text = if n.role == Role::List || n.role == Role::Group {
                nodes.iter().filter(|c| c.role == Role::Text && ancestors(&nodes, c).iter().any(|a| a.id == n.id)).map(|c| c.name.clone()).collect::<Vec<_>>().join("")
            } else { n.name.clone() };
            (n.role, text)
        }).collect();
        assert_eq!(reported, [
            (Role::Heading(1), String::from("Title")),
            (Role::Text, String::from("A paragraph.")),
            (Role::Group, String::from("A quote.")),
            (Role::List, String::from("An item")),
            (Role::Group, String::from("let x = 1;")),
        ]);
        assert_eq!(nodes.iter().filter(|n| n.role == Role::ListItem).count(), 1);
    }

    #[test]
    fn headings_report_their_level() {
        let levels: Vec<u8> = doc("# One\n\n### Three\n").accessibility().into_iter()
            .filter_map(|n| match n.role { Role::Heading(l) => Some(l), _ => None }).collect();
        assert_eq!(levels, [1, 3]);
    }

    #[test]
    fn heading_levels_are_numbered_one_through_six() {
        let levels: Vec<u8> = doc("# 1\n## 2\n### 3\n#### 4\n##### 5\n###### 6").accessibility().into_iter()
            .filter_map(|n| match n.role { Role::Heading(l) => Some(l), _ => None }).collect();
        assert_eq!(levels, [1, 2, 3, 4, 5, 6]);
    }
}

// ------------------------------------------------------------- wrapping

mod wrapping {
    use super::*;

    #[test]
    fn a_long_unordered_list_item_wraps() {
        assert_wrapped_like_a_paragraph(height(&format!("- {LONG}")), height(LONG), line());
    }

    #[test]
    fn a_long_ordered_list_item_wraps() {
        assert_wrapped_like_a_paragraph(height(&format!("1. {LONG}")), height(LONG), line());
    }

    #[test]
    fn a_long_list_item_with_inline_styles_wraps() {
        let styled = format!("**Bold** and `code` and a [link](#) — {LONG}");
        assert_wrapped_like_a_paragraph(height(&format!("- {styled}")), height(&styled), line());
    }

    /// A nested item: the parent's own row taken off, what is left is the
    /// nested row and the gap.
    #[test]
    fn a_long_nested_list_item_wraps() {
        let item = height(&format!("- parent\n    - {LONG}")) - height("- parent");
        assert_wrapped_like_a_paragraph(item, height(LONG), line());
    }

    #[test]
    fn a_long_table_cell_wraps() {
        let short = height("| A | B |\n| --- | --- |\n| one | two |");
        let long = height(&format!("| A | B |\n| --- | --- |\n| {LONG} | two |"));
        assert!(long >= short + line(), "the cell stayed one line tall ({long} against {short}) instead of wrapping");
    }

    #[test]
    fn a_nested_list_lays_out_as_many_rows_as_a_flat_one() {
        assert_same_row_count("- x\n    - y", "- x\n- y");
    }

    #[test]
    fn a_deeply_nested_list_lays_out_as_many_rows_as_a_flat_one() {
        // Flat as one list: three lists side by side would add the space
        // between blocks, which is not a row.
        assert_same_row_count("1. a\n    - b\n        - c\n2. d", "1. a\n2. b\n3. c\n4. d");
        assert_eq!(list_rows("1. a\n    - b\n        - c\n2. d").len(), 4);
    }

    #[test]
    fn a_loose_list_lays_out_like_a_tight_one() {
        assert_eq!(height("- one\n\n- two\n"), height("- one\n- two\n"));
    }

    /// An item's second block wraps exactly like a second item would: it
    /// starts in the item's text column, past the marker.
    #[test]
    fn a_continuation_block_starts_in_the_items_text_column() {
        let two_blocks = height(&format!("- {LONG}\n\n  {LONG}"));
        let two_items = height(&format!("- {LONG}\n- {LONG}"));
        assert_eq!(two_blocks, two_items, "an item's second block ({two_blocks}) did not wrap like a second item ({two_items})");
        let app = doc("- first block\n\n  second block\n");
        assert_eq!(app.bounds("first block").x, app.bounds("second block").x);
    }
}

// ------------------------------------------------------------- nested lists

mod nested {
    use super::*;

    #[test]
    fn a_nested_list_does_not_swallow_its_parents_text() {
        assert_eq!(list_rows("- x\n    - y"), [row("•", 0, "x"), row("•", 1, "y")]);
    }

    #[test]
    fn an_ordered_list_nested_in_an_unordered_one() {
        assert_eq!(list_rows("- x\n    1. y\n    2. z"), [row("•", 0, "x"), row("1.", 1, "y"), row("2.", 1, "z")]);
    }

    #[test]
    fn an_unordered_list_nested_in_an_ordered_one() {
        assert_eq!(list_rows("1. x\n    - y"), [row("1.", 0, "x"), row("•", 1, "y")]);
    }

    #[test]
    fn three_levels_of_nesting_each_keep_their_own_row() {
        assert_eq!(list_rows("- a\n    - b\n        - c"), [row("•", 0, "a"), row("•", 1, "b"), row("•", 2, "c")]);
    }

    #[test]
    fn a_parent_with_inline_styles_keeps_its_own_row() {
        assert_eq!(list_rows("- **bold** and `code` and a [link](#)\n    - child"), [row("•", 0, "bold and code and a link"), row("•", 1, "child")]);
    }

    #[test]
    fn a_nested_list_does_not_renumber_its_parents_siblings() {
        assert_eq!(list_rows("1. x\n    - y\n2. z"), [row("1.", 0, "x"), row("•", 1, "y"), row("2.", 0, "z")]);
    }

    /// Each task item has its own box: here the parent's is clear and the
    /// child's checked.
    #[test]
    fn nested_task_items_keep_their_own_checkboxes() {
        assert_eq!(list_rows("- [ ] parent\n    - [x] child"), [row("☐", 0, "parent"), row("☑", 1, "child")]);
    }

    /// An empty parent has no text row of its own: the child's row is the
    /// document's only line.
    #[test]
    fn a_parent_with_no_text_of_its_own_emits_no_row() {
        assert_eq!(list_rows("-\n    - child"), [row("•", 1, "child")]);
        assert_eq!(height("-\n    - child"), line(), "no blank row above the child");
    }

    #[test]
    fn a_list_that_follows_a_paragraph_does_not_absorb_it() {
        assert_eq!(list_rows("A paragraph.\n\n- item"), [row("•", 0, "item")]);
        assert_eq!(run_roles("A paragraph.\n\n- item"), [Role::Text, Role::ListItem]);
    }
}

// ------------------------------------------------------------- loose lists

mod loose {
    use super::*;

    #[test]
    fn a_loose_list_keeps_its_markers() {
        assert_eq!(list_rows("- one\n\n- two\n"), [row("•", 0, "one"), row("•", 0, "two")]);
    }

    #[test]
    fn a_loose_ordered_list_keeps_its_numbers() {
        assert_eq!(list_rows("1. one\n\n2. two\n\n3. three\n"), [row("1.", 0, "one"), row("2.", 0, "two"), row("3.", 0, "three")]);
    }

    #[test]
    fn loose_and_tight_lists_emit_the_same_rows() {
        for (loose, tight) in [
            ("- one\n\n- two\n", "- one\n- two\n"),
            ("1. one\n\n2. two\n", "1. one\n2. two\n"),
            ("- **bold** and `code` and a [link](#)\n\n- plain\n", "- **bold** and `code` and a [link](#)\n- plain\n"),
            ("- [ ] todo\n\n- [x] done\n", "- [ ] todo\n- [x] done\n"),
            ("- parent\n\n    - child\n", "- parent\n    - child\n"),
        ] {
            assert_loose_matches_tight(loose, tight);
        }
    }

    #[test]
    fn a_nested_loose_list_still_indents() {
        assert_eq!(list_rows("- parent\n\n    - child\n"), [row("•", 0, "parent"), row("•", 1, "child")]);
    }

    #[test]
    fn a_loose_item_is_announced_as_a_list_item() {
        assert_eq!(run_roles("- one\n\n- two\n"), [Role::ListItem, Role::ListItem], "a loose list read as paragraphs");
        assert_eq!(doc("- one\n\n- two\n").accessibility().into_iter().filter(|n| n.role == Role::ListItem).count(), 2);
    }

    /// One marker for the item; its second block draws none but keeps the
    /// marker's room.
    #[test]
    fn an_item_with_two_blocks_draws_one_marker() {
        assert_eq!(list_rows("- first block\n\n  second block\n"), [row("•", 0, "first block"), row("", 0, "second block")]);
        let app = doc("- first block\n\n  second block\n");
        assert_eq!(app.texts().iter().filter(|t| *t == "•").count(), 1);
        assert!(app.bounds("second block").x > app.bounds("•").x, "in the text column");
    }

    #[test]
    fn an_items_second_paragraph_does_not_burn_a_number() {
        assert_eq!(list_rows("1. one\n\n   still one\n\n2. two\n"), [row("1.", 0, "one"), row("", 0, "still one"), row("2.", 0, "two")]);
    }

    /// The item is one list item to assistive technology, its second block
    /// a text block inside it, not a second item.
    #[test]
    fn a_continuation_block_is_announced_as_a_paragraph() {
        assert_eq!(run_roles("- first block\n\n  second block\n"), [Role::ListItem, Role::Text]);
        assert_eq!(doc("- first block\n\n  second block\n").accessibility().into_iter().filter(|n| n.role == Role::ListItem).count(), 1);
    }

    #[test]
    fn a_paragraph_after_a_list_is_still_a_paragraph() {
        assert_eq!(run_roles("- one\n\n- two\n\nAfter the list.\n"), [Role::ListItem, Role::ListItem, Role::Text]);
    }

    #[test]
    fn a_block_after_a_nested_list_belongs_to_the_item_that_held_it() {
        let source = "- parent\n\n    - child\n\n  after the child\n";
        assert_eq!(list_rows(source), [row("•", 0, "parent"), row("•", 1, "child"), row("", 0, "after the child")]);
        let app = doc(source);
        assert_eq!(app.bounds("after the child").x, app.bounds("parent").x, "aligned with the parent's own text");
    }
}

// ------------------------------------------------------------- streaming

mod streaming {
    use super::*;

    /// The document is there on its first frame.
    #[test]
    fn the_first_parse_is_synchronous() {
        let app = streamed(HostCell::new(String::from("# Hello")));
        assert_eq!(rendered_text(&app), "Hello");
        assert_eq!(app.accessibility()[0].role, Role::Heading(1));
    }

    #[test]
    fn append_extends_the_document() {
        let source = HostCell::new(String::from("Hello"));
        let mut app = streamed(source.clone());
        source.update(|s| s.push_str(", world"));
        app.advance(16.0);
        assert_eq!(rendered_text(&app), "Hello, world");
    }

    #[test]
    fn appending_nothing_is_inert() {
        let source = HostCell::new(String::from("Hello ![i](i.png)"));
        let (mut app, builds) = counted(source.clone());
        assert_eq!(builds.get(), 1);
        source.update(|s| s.push_str(""));
        app.advance(16.0);
        assert_eq!(builds.get(), 1, "an empty delta rebuilt the document");
        assert_eq!(source.peek(), "Hello ![i](i.png)");
    }

    /// Five changes before the next frame cost one rebuild, not five.
    #[test]
    fn deltas_arriving_during_a_parse_coalesce() {
        let source = HostCell::new(String::from("one ![i](i.png)"));
        let (mut app, builds) = counted(source.clone());
        for delta in [" two", " three", " four", " five", " six"] { source.update(|s| s.push_str(delta)); }
        app.advance(16.0);
        assert_eq!(builds.get(), 2, "five deltas cost one extra build");
        assert_eq!(rendered_text(&app), "one i two three four five six");
    }

    #[test]
    fn a_long_stream_lands_on_the_final_source() {
        let source = HostCell::new(String::new());
        let mut app = streamed(source.clone());
        let mut expected = String::new();
        for i in 0..200 {
            let delta = format!("{i} ");
            expected.push_str(&delta);
            source.update(|s| s.push_str(&delta));
            if i % 7 == 0 { app.advance(16.0); }
        }
        app.advance(16.0);
        assert_eq!(source.peek(), expected);
        assert_eq!(rendered_text(&app), expected.trim_end());
    }

    #[test]
    fn setting_the_same_source_does_not_reparse() {
        let source = HostCell::new(String::from("Same ![i](i.png)"));
        let (mut app, builds) = counted(source.clone());
        assert_eq!(builds.get(), 1);
        source.set(String::from("Same ![i](i.png)"));
        app.advance(16.0);
        assert_eq!(builds.get(), 1, "an unchanged source rebuilt the document");
        source.set(String::from("Different ![i](i.png)"));
        app.advance(16.0);
        assert_eq!(builds.get(), 2);
    }

    /// The document changed and then removed in one frame: harmless.
    #[test]
    fn dropping_the_document_mid_parse_is_harmless() {
        let shown = HostCell::new(true);
        let source = HostCell::new(String::from("start"));
        let (sh, so) = (shown.clone(), source.clone());
        let mut app = Harness::rx(400.0, 300.0, move |cx| {
            let doc = cx.input(so.peek());
            let s = so.clone();
            cx.effect(move |cx| s.get(cx), move |cx, v| cx[doc] = v);
            let on = cx.input(true);
            let sh = sh.clone();
            cx.effect(move |cx| sh.get(cx), move |cx, v| cx[on] = v);
            rx::column().child(rx::show(move |cx| cx[on]).then(move |_| Markdown::new(doc).into())).into()
        });
        assert!(app.exists("start"));
        source.set(String::from("start more"));
        shown.set(false);
        app.advance(16.0);
        assert!(!app.exists("start more") && !app.exists("start"));
    }
}
