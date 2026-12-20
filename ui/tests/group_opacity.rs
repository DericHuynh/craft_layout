//! Group opacity: a translucent element's subtree is drawn as one layer and
//! then faded, so where its children overlap only the top one shows (as
//! CSS `opacity` does), not the two blended through each other. Checked on
//! every renderer that draws pixels or documents.

use craft_ui::prelude::*;
use craft_ui::render::soft::{self, Glyphs};
use std::rc::Rc;

/// A half-opaque group: red at x 0..20, blue over it at x 10..30.
fn app() -> Harness {
    Harness::rx(40.0, 20.0, |_| {
        column()
            .w(px(40.0))
            .h(px(20.0))
            .opacity(0.5)
            .child(column().w(px(20.0)).h(px(20.0)).bg(rgb(0xff0000)))
            .child(column().w(px(20.0)).h(px(20.0)).bg(rgb(0x0000ff)).place(At::overlay(|at| at.top(px(0.0)).left(px(10.0)))))
            .into()
    })
}

fn close(a: Rgba, b: Rgba) -> bool {
    (a.r - b.r).abs() < 0.02 && (a.g - b.g).abs() < 0.02 && (a.b - b.b).abs() < 0.02
}

#[test]
fn the_software_renderer_fades_a_group_as_one_layer() {
    let h = app();
    let scene = h.paint();
    let mut line = vec![Rgba::WHITE; 40];
    let mut row = Vec::new();
    soft::render_lines(&scene, 40, 20, Rgba::WHITE, &mut Glyphs::new(), &mut |_, _| Rc::from([]), &mut line, |y, l| if y == 10 { row = l.to_vec() });
    let (red_alone, overlap, blue_alone) = (row[5], row[15], row[25]);
    let half = |c: Rgba| Rgba { r: 0.5 + 0.5 * c.r, g: 0.5 + 0.5 * c.g, b: 0.5 + 0.5 * c.b, a: 1.0 };
    assert!(close(red_alone, half(rgb(0xff0000).into())), "red at half: {red_alone:?}");
    assert!(close(blue_alone, half(rgb(0x0000ff).into())), "blue at half: {blue_alone:?}");
    assert!(close(overlap, blue_alone), "the overlap shows only the top child: {overlap:?} vs {blue_alone:?}");
}

#[test]
fn the_svg_writer_fades_a_group_as_one_layer() {
    let svg = app().svg();
    assert!(svg.contains("<g opacity=\"0.500\">"), "the group is one faded layer: {svg}");
    // Its members are drawn at full opacity inside it.
    let inside = &svg[svg.find("<g opacity").unwrap()..];
    assert!(!inside.contains(" opacity=\"0.500\"/>"), "members are not faded again: {inside}");
}
