//! Hit slop (`GEOMETRY.md` §3): the area that takes pointer events reaches
//! past the painted shape, without changing how the element looks or lays
//! out, and its extent grows with it so pruned hit testing still finds it.
//! Every frame is checked against a full repaint.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Small,
    Round,
    After,
}
impl Names<kind::Id> for Ids {}

fn click(app: &mut WebApp, at: (f32, f32), count: &Rc<Cell<u32>>) -> bool {
    let before = count.get();
    app.harness().click(at);
    count.get() > before
}

#[test]
fn a_small_targets_hits_reach_past_its_shape() {
    let (small, round) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (s, r) = (small.clone(), round.clone());
    let mut app = WebApp::rx(400.0, 300.0, move |_| {
        let (s, r) = (s.clone(), r.clone());
        column()
            .p(px(60.0))
            .gap(Axes::BOTH, px(60.0))
            .child(column().id(Ids::Small).w(px(16.0)).h(px(16.0)).bg(rgb(0x334155)).hit_slop(12.0).on(Click, move |_, _| s.set(s.get() + 1)))
            .child(column().id(Ids::Round).w(px(24.0)).h(px(24.0)).rounded_full().bg(rgb(0x7c3aed)).hit_slop(8.0).on(Click, move |_, _| r.set(r.get() + 1)))
            .child(column().id(Ids::After).w(px(16.0)).h(px(16.0)))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let b = app.harness().bounds(Ids::Small);
    assert_eq!((b.width, b.height), (16.0, 16.0), "it looks and lays out as before");
    assert_eq!(app.harness().bounds(Ids::Round).y, b.bottom() + 60.0, "its neighbours do not move");
    assert!(click(&mut app, (b.x + 8.0, b.y - 10.0), &small), "10 px above: within the slop");
    assert!(click(&mut app, (b.right() + 11.0, b.bottom() + 11.0), &small), "past the corner: a square target stays square");
    assert!(!click(&mut app, (b.x + 8.0, b.y - 14.0), &small), "14 px above: past it");
    let c = app.harness().bounds(Ids::Round);
    let (cx, cy) = (c.x + 12.0, c.y + 12.0);
    assert!(click(&mut app, (cx, c.y - 6.0), &round), "6 px above the circle");
    // A round target grows as a circle of radius 20: its box's corner is not in it.
    assert!(!click(&mut app, (c.x - 6.0, c.y - 6.0), &round), "beyond the grown circle, inside the grown box");
    assert!(click(&mut app, (cx + 13.0, cy + 13.0), &round), "on the grown circle's diagonal");
}
