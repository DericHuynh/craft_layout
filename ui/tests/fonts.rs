//! Phase I, fonts: families and stacks (`font_family`, `font`,
//! `font_mono`), platform fonts through a font source, and OpenType
//! features (`tabular_nums`, `slashed_zero`).
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::text::FontFeature;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { A, B }
impl Names<kind::Id> for Ids {}

/// The widths of two texts set alike, and their first glyph ids.
fn pair(a: &'static str, b: &'static str, style: for<'b> fn(Element<'b>) -> Element<'b>) -> ((f32, u32), (f32, u32)) {
    let app = Harness::rx(800.0, 200.0, move |_| column().items_start()
        .child(style(column().id(Ids::A)).child(craft_ui::rx::Text::data(a)))
        .child(style(column().id(Ids::B)).child(craft_ui::rx::Text::data(b)))
        .into());
    let scene = app.paint();
    let first = |i: usize| scene.glyphs.get(i).id;
    let (wa, wb) = (app.bounds(Ids::A).width, app.bounds(Ids::B).width);
    ((wa, first(0)), (wb, first(a.chars().count())))
}

#[test]
fn tabular_figures_are_one_width() {
    let ((ones, _), (zeros, _)) = pair("1111", "0000", |d| d.text_xl());
    assert!((ones - zeros).abs() > 1.0, "Inter's figures differ in width by default: {ones} vs {zeros}");
    let ((ones, _), (zeros, _)) = pair("1111", "0000", |d| d.text_xl().tabular_nums());
    assert!((ones - zeros).abs() < 0.01, "tabular figures share a width: {ones} vs {zeros}");
}

#[test]
fn features_inherit_and_turn_off_below() {
    // Set on a parent, read by the text two levels down.
    let app = Harness::rx(400.0, 100.0, |_| column().items_start().font_feature(FontFeature::TabularNums)
        .child(column().child(column().id(Ids::A).child(craft_ui::rx::Text::fixed("1111"))))
        .child(column().child(column().id(Ids::B).child(craft_ui::rx::Text::fixed("0000"))))
        .into());
    let (ones, zeros) = (app.bounds(Ids::A).width, app.bounds(Ids::B).width);
    assert!((ones - zeros).abs() < 0.01, "inherited tabular figures: {ones} vs {zeros}");
    // `normal_nums` turns numeric features back off below.
    let ((ones, _), (zeros, _)) = pair("1111", "0000", |d| d.tabular_nums().normal_nums());
    assert!((ones - zeros).abs() > 1.0, "proportional again: {ones} vs {zeros}");
}

/// A monospace family from the platform, when this machine has one: its
/// glyphs share a width, and a missing family earlier in the stack falls
/// through to it.
#[test]
fn stacks_fall_through_to_platform_fonts() {
    craft_ui::text::set_font_source(craft_ui::text::system_font_source);
    let mono = ["liberation mono", "dejavu sans mono", "noto sans mono", "menlo", "consolas"].into_iter().find(|f| !craft_ui::text::system_font_source(f).is_empty());
    let Some(mono) = mono else {
        eprintln!("no platform monospace font found; skipping");
        return;
    };
    let mono: &'static str = Box::leak(format!("No Such Font, {mono}").into_boxed_str());
    let app = Harness::rx(800.0, 200.0, move |_| column().items_start()
        .child(column().id(Ids::A).font_family(mono).child(craft_ui::rx::Text::fixed("iiii")))
        .child(column().id(Ids::B).font_family(mono).child(craft_ui::rx::Text::fixed("WWWW")))
        .into());
    let (i, w) = (app.bounds(Ids::A).width, app.bounds(Ids::B).width);
    assert!((i - w).abs() < 0.01, "monospaced: {i} vs {w}");
    let app = Harness::rx(800.0, 200.0, |_| column().items_start().child(column().id(Ids::A).child(craft_ui::rx::Text::fixed("iiii"))).child(column().id(Ids::B).child(craft_ui::rx::Text::fixed("WWWW"))).into());
    assert!(app.bounds(Ids::B).width > app.bounds(Ids::A).width * 1.5, "Inter is proportional");
}

craft_ui::messages! {
    /// A message with an inserted name.
    pub enum NoteMsg in note_msg_views {
        Replied(String) => "{0}: 5 new",
    }
}

/// An RTL name inside an English message keeps the sentence's order (the
/// colon and count stay after the name), and the text has no isolation
/// characters (U+2068, U+2069) to show, read aloud or copy.
#[test]
fn inserted_values_are_isolated_without_isolation_characters() {
    let colon = Harness::rx(200.0, 100.0, |_| column().child(craft_ui::rx::Text::fixed(":")).into()).paint().glyphs.get(0).id;
    let app = Harness::rx(600.0, 100.0, |_| column().items_start().child(msg(NoteMsg::Replied("שלום".into())).id(Ids::A)).into());
    let text = app.text(Ids::A);
    assert_eq!(text, "שלום: 5 new");
    assert!(!text.contains(['\u{2068}', '\u{2069}']));
    let scene = app.paint();
    let glyphs: Vec<_> = (0..scene.glyphs.len()).map(|i| scene.glyphs.get(i)).collect();
    let colon_x = glyphs.iter().find(|g| g.id == colon).expect("a colon").x;
    // The name's glyphs (the bundled Inter has no Hebrew: fallback or
    // .notdef) are the four leftmost.
    let mut xs: Vec<f32> = glyphs.iter().map(|g| g.x).collect();
    xs.sort_by(f32::total_cmp);
    assert!(xs[3] < colon_x, "the colon follows the name, not before it: {glyphs:?}");
}
