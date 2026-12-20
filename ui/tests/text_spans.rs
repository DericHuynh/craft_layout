//! Phase I, rich runs: `text_spans` gives runs of one text their own
//! weight, slant, color and decoration, shaped and broken as one text.
//!
//! Harnesses share the thread's runtime, so each is read right after it is
//! mounted.

use craft_ui::render::PaintOp;
use craft_ui::style::Background;
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { T, Plain }
impl Names<kind::Id> for Ids {}

/// One painted glyph run: its font, color and slant, and where its glyphs
/// start and end on the x axis and their baseline.
#[derive(Debug, Clone, Copy)]
struct Run { font: u32, color: Rgba, skew: f32, count: u32, left: f32, baseline: f32 }

/// The glyph runs and the solid quads (decorations) a view paints.
fn painted(app: &Harness) -> (Vec<Run>, Vec<(Bounds, Rgba)>) {
    let scene = app.paint();
    let mut runs = Vec::new();
    let mut quads = Vec::new();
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

const RED: Rgba = Rgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };

#[test]
fn a_bold_run_takes_its_own_font_and_widens_the_text() {
    let app = Harness::rx(800.0, 200.0, |_| column().items_start()
        .child(label([span(Text::untranslated("Deploy ")), span(Text::untranslated("failed")).font_bold(), span(Text::untranslated(" today"))]).id(Ids::T))
        .child(label(Text::untranslated("Deploy failed today")).id(Ids::Plain))
        .into());
    let (runs, _) = painted(&app);
    // Three runs for the rich text (regular, bold, regular), one for the plain.
    assert_eq!(runs.iter().map(|run| run.count).collect::<Vec<_>>(), [7, 6, 6, 19]);
    assert_eq!(runs[0].font, runs[2].font);
    assert_eq!(runs[0].font, runs[3].font, "the runs that set nothing use the element's font");
    assert_ne!(runs[1].font, runs[0].font, "the bold run has its own instance");
    assert!(runs.iter().take(3).all(|run| (run.baseline - runs[0].baseline).abs() < 0.01), "one line");
    assert!(runs[0].left < runs[1].left && runs[1].left < runs[2].left);
    let (rich, plain) = (app.bounds(Ids::T).width, app.bounds(Ids::Plain).width);
    assert!(rich > plain + 0.5, "bold glyphs are wider: {rich} vs {plain}");
    // Read and copied as the runs joined.
    assert_eq!(app.text(Ids::T), "Deploy failed today");
}

#[test]
fn a_colored_run_paints_its_glyphs_in_its_color() {
    let app = Harness::rx(800.0, 200.0, |_| column().items_start()
        .child(label([span(Text::untranslated("3 of 5 checks ")), span(Text::untranslated("failed")).text_color(RED)]).id(Ids::T))
        .into());
    let (runs, _) = painted(&app);
    assert_eq!(runs.len(), 2);
    assert_eq!((runs[0].count, runs[1].count), (14, 6));
    assert_eq!(runs[1].color, RED);
    assert_ne!(runs[0].color, RED);
    assert_eq!(runs[0].font, runs[1].font, "a color changes no glyph");
    // Color alone leaves the text exactly as wide as the plain one.
    let rich = app.bounds(Ids::T).width;
    let plain = Harness::rx(800.0, 200.0, |_| column().items_start().child(label(Text::untranslated("3 of 5 checks failed")).id(Ids::Plain)).into());
    assert_eq!(rich, plain.bounds(Ids::Plain).width);
}

#[test]
fn a_decoration_lies_under_its_run_only() {
    let app = Harness::rx(800.0, 200.0, |_| column().items_start()
        .child(label([span(Text::untranslated("See ")), span(Text::untranslated("the report")).underline().text_color(RED), span(Text::untranslated(" and ")), span(Text::untranslated("old")).line_through()]).id(Ids::T))
        .into());
    let (runs, quads) = painted(&app);
    assert_eq!(runs.iter().map(|run| run.count).collect::<Vec<_>>(), [4, 10, 8]);
    assert_eq!(quads.len(), 2, "an underline and a line through: {quads:?}");
    let (underline, strike) = (quads[0], quads[1]);
    // The underline starts where "the report" does, ends where " and " starts, and is the run's color.
    assert!((underline.0.x - runs[1].left).abs() < 0.01, "{underline:?} vs {runs:?}");
    assert!((underline.0.x + underline.0.width - runs[2].left).abs() < 0.01);
    assert_eq!(underline.1, RED);
    assert!(underline.0.y > runs[1].baseline, "under the baseline");
    // The line through covers "old", the last three glyphs, above the baseline.
    let bounds = app.bounds(Ids::T);
    assert!((strike.0.x + strike.0.width - (bounds.x + bounds.width)).abs() < 0.01);
    assert!(strike.0.x > runs[2].left && strike.0.y < runs[2].baseline);
}

#[test]
fn runs_break_into_lines_as_one_text() {
    // Wide enough for "aaaa bbbb" but not for the third word: the break
    // falls inside the bold run, which then paints on both lines.
    let app = Harness::rx(800.0, 200.0, |_| column().items_start()
        .child(label([span(Text::untranslated("aaaa ")), span(Text::untranslated("bbbb cccc")).font_bold()]).id(Ids::T).w(px(90.0)))
        .into());
    let (runs, _) = painted(&app);
    // The space the first line ends on hangs unpainted: 13 of 14.
    assert_eq!(runs.iter().map(|run| run.count).collect::<Vec<_>>(), [5, 8], "a regular run, then one bold run over both lines");
    assert_ne!(runs[0].font, runs[1].font);
    // The glyphs' baselines: "aaaa bbbb" on the first line, "cccc" on the second.
    let scene = app.paint();
    let glyphs: Vec<(f32, f32)> = (0..scene.glyphs.len()).map(|i| { let g = scene.glyphs.get(i); (g.x, g.y) }).collect();
    let first = glyphs[0].1;
    assert_eq!(glyphs.iter().filter(|g| (g.1 - first).abs() < 0.5).count(), 9, "{glyphs:?}");
    let second = glyphs[9].1;
    assert!(second > first + 10.0 && glyphs[9..].iter().all(|g| (g.1 - second).abs() < 0.5), "{glyphs:?}");
    assert!((glyphs[9].0 - app.bounds(Ids::T).x).abs() < 0.01, "the second line starts at the left");
}

#[test]
fn an_italic_run_slants_and_the_element_style_fills_the_rest() {
    let app = Harness::rx(800.0, 200.0, |_| column().items_start()
        .child(label([span(Text::untranslated("plain ")), span(Text::untranslated("slanted")).italic()]).id(Ids::T).font_bold().text_color(RED))
        .into());
    let (runs, _) = painted(&app);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].skew, 0.0);
    assert!(runs[1].skew > 0.0);
    // Both runs take the element's weight and color, which neither sets.
    assert_eq!((runs[0].color, runs[1].color), (RED, RED));
    assert_eq!(runs[0].font, runs[1].font);
}

#[test]
fn a_token_color_follows_the_theme() {
    let app = Harness::rx(800.0, 200.0, |_| column().items_start()
        .child(label([span(Text::untranslated("status: ")), span(Text::untranslated("failed")).text_color(craft_ui::theme::colors().danger)]).id(Ids::T))
        .into());
    let theme = craft_ui::theme::colors();
    let (before, base) = (painted(&app).0[1].color, painted(&app).0[0].color);
    assert_ne!(before, base, "the run has the token's color, not the element's");
    env::set(env::Theme, Theme::dark().into());
    let runs = painted(&app).0;
    env::set(env::Theme, Theme::light().into());
    assert_eq!(runs.len(), 2);
    assert_ne!(runs[1].color, before, "the run's color is resolved again with the theme");
    assert_ne!(runs[0].color, base, "as the element's is");
    let _ = theme;
}
