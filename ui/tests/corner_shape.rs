//! Superellipse corners (`Styled::corner_shape`, `squircle`; `GEOMETRY.md`
//! §3): painted, clipped and hit as one shape. Every frame is checked
//! against a full repaint.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Round, Squircle }
impl Names<kind::Id> for Ids {}

#[test]
fn a_squircle_is_hit_on_its_fuller_corners() {
    let (round, squircle) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (r, s) = (round.clone(), squircle.clone());
    let mut app = WebApp::rx(400.0, 200.0, move |_| {
        let (r, s) = (r.clone(), s.clone());
        row().gap(Axes::BOTH, px(20.0)).p(px(20.0))
            .child(column().id(Ids::Round).w(px(100.0)).h(px(100.0)).rounded(px(40.0)).bg(rgb(0x334155)).on(Click, move |_, _| r.set(r.get() + 1)))
            .child(column().id(Ids::Squircle).w(px(100.0)).h(px(100.0)).rounded(px(40.0)).squircle().bg(rgb(0x7c3aed)).overflow_hidden().on(Click, move |_, _| s.set(s.get() + 1))
                .child(column().w(px(100.0)).h(px(100.0)).bg(rgb(0xf59e0b))))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let (a, b) = (app.harness().bounds(Ids::Round), app.harness().bounds(Ids::Squircle));
    // 8 px in from the top-left corner along the diagonal: outside a round
    // corner of radius 40 (its curve is 40(1 − 1/√2) ≈ 11.7 in), inside a
    // squircle's (40(1 − 2^-1/4) ≈ 6.4 in).
    app.harness().click((a.x + 8.0, a.y + 8.0));
    assert_eq!(round.get(), 0, "outside the round corner");
    app.harness().click((b.x + 8.0, b.y + 8.0));
    assert_eq!(squircle.get(), 1, "inside the squircle's corner");
    // 5 px in is outside even the squircle.
    app.harness().click((b.x + 5.0, b.y + 5.0));
    assert_eq!(squircle.get(), 1, "outside its curve");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Concave { Scoop, Notch, Card, Inner }
impl Names<kind::Id> for Concave {}

/// Concave corners (`corner_shape` below 0): a scoop cuts a quarter circle
/// from each corner and a notch its square, from hits as from paint; and a
/// scooped card keeps its content clear of the cuts (`avoid_corners`).
#[test]
fn concave_corners_are_cut_from_hits_and_layout() {
    let hits = Rc::new(Cell::new([0u32; 2]));
    let h = hits.clone();
    let mut app = WebApp::rx(500.0, 200.0, move |_| {
        let (a, b) = (h.clone(), h.clone());
        row().gap(Axes::BOTH, px(20.0)).p(px(20.0))
            .child(column().id(Concave::Scoop).w(px(100.0)).h(px(100.0)).rounded(px(40.0)).scoop().bg(rgb(0x16a34a))
                .on(Click, move |_, _| { let [s, n] = a.get(); a.set([s + 1, n]) }))
            .child(column().id(Concave::Notch).w(px(100.0)).h(px(100.0)).rounded(px(40.0)).notch().bg(rgb(0xea580c))
                .on(Click, move |_, _| { let [s, n] = b.get(); b.set([s, n + 1]) }))
            .child(column().id(Concave::Card).w(px(120.0)).h(px(80.0)).rounded(px(30.0)).scoop().p(px(2.0)).avoid_corners().bg(rgb(0x1e293b))
                .child(column().id(Concave::Inner).size_full().bg(rgb(0x38bdf8)).child(Text::fixed("Content"))))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let (scoop, notch) = (app.harness().bounds(Concave::Scoop), app.harness().bounds(Concave::Notch));
    // 20 px in along the diagonal is 28.3 from the corner, inside the
    // scoop's cut (radius 40); 30 px in is 42.4 from it, past the cut.
    app.harness().click((scoop.x + 20.0, scoop.y + 20.0));
    assert_eq!(hits.get()[0], 0, "in the scoop's cut");
    app.harness().click((scoop.x + 30.0, scoop.y + 30.0));
    assert_eq!(hits.get()[0], 1, "past the scoop's cut");
    // The notch cuts its corner's 40 × 40 square: in it a miss, beside it a hit.
    app.harness().click((notch.x + 35.0, notch.y + 35.0));
    assert_eq!(hits.get()[1], 0, "in the notch");
    app.harness().click((notch.x + 45.0, notch.y + 5.0));
    app.harness().click((notch.x + 5.0, notch.bottom() - 45.0));
    assert_eq!(hits.get()[1], 2, "beside the notch, along both sides");
    // The scooped card's content box: inset r/√2 a side (its diagonal on
    // the scoop's arc), with the padding below that.
    let (card, inner) = (app.harness().bounds(Concave::Card), app.harness().bounds(Concave::Inner));
    let inset = 30.0 / 2f32.sqrt();
    assert!((inner.x - card.x - inset).abs() < 0.51 && (inner.y - card.y - inset).abs() < 0.51, "{inner:?} in {card:?}");
    assert!((card.right() - inner.right() - inset).abs() < 0.51 && (card.bottom() - inner.bottom() - inset).abs() < 0.51);
    // Its corners are past the cuts: at least the radius from each card corner.
    for (x, y, cx, cy) in [(inner.x, inner.y, card.x, card.y), (inner.right(), inner.bottom(), card.right(), card.bottom())] {
        assert!((x - cx).hypot(y - cy) >= 30.0 - 0.75, "({x}, {y}) is in the cut at ({cx}, {cy})");
    }
}
