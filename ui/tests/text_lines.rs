//! Phase I, lines: `line_clamp`, `text_balance`, `text_pretty`,
//! `truncate_middle` and `text_fit`, read from the painted glyphs.
//!
//! Harnesses share the thread's runtime, so each is read right after it is
//! mounted.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { T }
impl Names<kind::Id> for Ids {}

/// What one mounted text shows.
struct Shown {
    /// (glyph id, x, baseline) in paint order.
    glyphs: Vec<(u32, f32, f32)>,
    /// Each line's (left, right), top to bottom.
    rows: Vec<(f32, f32)>,
    bounds: Bounds,
}

fn show(width: f32, el: impl for<'b> FnOnce(&mut Ui<'b>) -> Element<'b>) -> Shown {
    let app = Harness::rx(600.0, 400.0, move |cx| column().items_start().child(el(cx).id(Ids::T).w(px(width))).into());
    let scene = app.paint();
    let g = &scene.glyphs;
    let glyphs: Vec<(u32, f32, f32)> = (0..g.len()).map(|i| { let p = g.get(i); (p.id, p.x, p.y) }).collect();
    let mut rows: Vec<(f32, f32, f32)> = Vec::new();
    for &(_, x, y) in &glyphs {
        match rows.iter_mut().find(|r| (r.0 - y).abs() < 0.5) {
            Some(r) => { r.1 = r.1.min(x); r.2 = r.2.max(x); }
            None => rows.push((y, x, x)),
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    Shown { glyphs, rows: rows.into_iter().map(|r| (r.1, r.2)).collect(), bounds: app.bounds(Ids::T) }
}

const PROSE: &str = "Reactive layout with proofs: every frame is checked against a full repaint, and text wraps where it breaks.";

#[test]
fn line_clamp_keeps_its_lines_and_ends_in_an_ellipsis() {
    let free = show(160.0, move |_| column().text_sm().child(craft_ui::rx::Text::data(PROSE)));
    assert!(free.rows.len() > 3, "the prose wraps to more than three lines: {}", free.rows.len());
    let line = free.bounds.height / free.rows.len() as f32;
    let clamped = show(160.0, move |_| column().text_sm().line_clamp(2).child(craft_ui::rx::Text::data(PROSE)));
    assert_eq!(clamped.rows.len(), 2, "two lines show");
    assert!((clamped.bounds.height - 2.0 * line).abs() < 0.5, "the box is two lines tall: {} vs line {line}", clamped.bounds.height);
    assert!(clamped.glyphs.len() < free.glyphs.len());
    let last = clamped.glyphs.len() - 1;
    assert_ne!(clamped.glyphs[last].0, free.glyphs[last].0, "the second line ends in the ellipsis");
    // A clamp the text fits in changes nothing.
    assert_eq!(show(160.0, move |_| column().text_sm().line_clamp(20).child(craft_ui::rx::Text::data(PROSE))).glyphs.len(), free.glyphs.len());
}

#[test]
fn balanced_lines_are_about_equal_and_keep_their_count() {
    let heading = "A heading that wraps onto a second line";
    let greedy = show(300.0, move |_| column().text_xl().child(craft_ui::rx::Text::data(heading)));
    let balanced = show(300.0, move |_| column().text_xl().text_balance().child(craft_ui::rx::Text::data(heading)));
    assert_eq!(greedy.rows.len(), 2);
    assert_eq!(balanced.rows.len(), 2, "balancing keeps the line count");
    let spread = |rows: &[(f32, f32)]| (rows[0].1 - rows[0].0 - (rows[1].1 - rows[1].0)).abs();
    assert!(spread(&balanced.rows) < spread(&greedy.rows) / 2.0, "balanced {:?} vs greedy {:?}", balanced.rows, greedy.rows);
    assert_eq!(balanced.bounds.height, greedy.bounds.height, "the box keeps its size");
}

#[test]
fn pretty_lines_leave_no_short_last_line() {
    let text = "Every frame is checked against a full repaint of it";
    // A width at which greedy wrapping leaves a short last line.
    let mut width = 120.0;
    let greedy = loop {
        let shown = show(width, move |_| column().text_sm().child(craft_ui::rx::Text::data(text)));
        let last = *shown.rows.last().unwrap();
        if shown.rows.len() >= 2 && (last.1 - last.0) < width / 4.0 { break shown; }
        width += 4.0;
        assert!(width < 400.0, "no width leaves a short last line");
    };
    let pretty = show(width, move |_| column().text_sm().text_pretty().child(craft_ui::rx::Text::data(text)));
    assert_eq!(pretty.rows.len(), greedy.rows.len(), "the line count holds");
    let (g, p) = (greedy.rows.last().unwrap(), pretty.rows.last().unwrap());
    assert!(p.1 - p.0 > g.1 - g.0, "the last line took words: {:?} vs {:?}", pretty.rows, greedy.rows);
}

#[test]
fn a_middle_ellipsis_keeps_the_start_and_the_end() {
    let path = "/home/ada/projects/craft/ui/src/style/color.rs";
    let full = show(560.0, move |_| column().text_sm().child(craft_ui::rx::Text::data(path)));
    let middle = show(150.0, move |_| column().text_sm().truncate_middle().child(craft_ui::rx::Text::data(path)));
    let end = show(150.0, move |_| column().text_sm().truncate().child(craft_ui::rx::Text::data(path)));
    assert_eq!(middle.rows.len(), 1, "one line");
    assert!(middle.glyphs.len() < full.glyphs.len());
    assert_eq!(middle.glyphs.first().unwrap().0, full.glyphs.first().unwrap().0, "it starts as the text does");
    assert_eq!(middle.glyphs.last().unwrap().0, full.glyphs.last().unwrap().0, "and ends as the text does");
    assert_ne!(end.glyphs.last().unwrap().0, full.glyphs.last().unwrap().0, "an end ellipsis loses the end");
    assert!(middle.rows[0].1 <= middle.bounds.x + middle.bounds.width, "within the box");
}

#[test]
fn fitting_text_shrinks_to_its_box() {
    let big = show(400.0, move |_| column().text_3xl().text_fit().child(craft_ui::rx::Text::fixed("1,234,567")));
    let small = show(80.0, move |_| column().text_3xl().text_fit().child(craft_ui::rx::Text::fixed("1,234,567")));
    assert_eq!(small.rows.len(), 1, "one line");
    assert!(small.rows[0].1 <= small.bounds.x + small.bounds.width + 1.0, "glyphs stay in the 80 px box: {:?} in {:?}", small.rows, small.bounds);
    assert!(small.bounds.height < big.bounds.height, "the line shrank with the font");
    assert!(big.rows[0].1 - big.rows[0].0 > small.rows[0].1 - small.rows[0].0);
}
