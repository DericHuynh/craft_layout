//! Absolute elements placed from the far edges (CSS `right`, `bottom`).

use craft_ui::prelude::*;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Fixed,
    ContentSized,
    Fraction,
}

impl Names<kind::Id> for Ids {}


#[test]
fn absolute_right_and_bottom_insets() {
    let app = Harness::rx(800.0, 600.0, |_| {
        column()
            .size_full()
            .child(column().id(Ids::Fixed).w(px(100.0)).h(px(50.0)).place(At::overlay(|at| at.right(px(16.0)).bottom(px(16.0)))))
            .child(portal(column().id(Ids::ContentSized).child(column().w(px(100.0)).h(px(50.0))).place(At::overlay(|at| at.right(px(16.0)).bottom(px(16.0))))))
            .child(column().id(Ids::Fraction).w(px(100.0)).h(px(10.0)).place(At::overlay(|at| at.right(relative(0.25)).top_0())))
            .into()
    });
    for id in [Ids::Fixed, Ids::ContentSized] {
        let b = app.bounds(id);
        assert_eq!((b.x, b.y, b.width, b.height), (684.0, 534.0, 100.0, 50.0), "{id:?}");
    }
    let b = app.bounds(Ids::Fraction);
    assert_eq!(b.x + b.width, 600.0, "a quarter of the width in from the right");
}
