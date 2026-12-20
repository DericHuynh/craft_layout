//! Changes made while a subtree is hidden (a page you left) show when it
//! comes back: its layout is the one a fresh mount of the final state gets,
//! without anything else having to touch it.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Row, Below, Grow }
impl Names<kind::Id> for Ids {}

fn build(big: HostCell<bool>, shown: HostCell<bool>, label: HostCell<String>) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> {
    move |_| column().size_full()
        .child(column().style_with(move |cx, s| if shown.get(cx) { s } else { s.hidden() })
            .child(row().id(Ids::Row).gap_2().items_center()
                .child(text(move |cx| Text::data(label.get(cx))))
                .child(column().id(Ids::Grow).style_with(move |cx, s| s.h(px(if big.get(cx) { 40.0 } else { 24.0 })).w(px(24.0)))))
            .child(column().id(Ids::Below).h(px(20.0))))
        .into()
}

#[test]
fn sizes_changed_while_hidden_show_when_shown() {
    let (big, shown, label) = (HostCell::new(false), HostCell::new(true), HostCell::new(String::from("Page 1")));
    let mut app = Harness::rx(300.0, 300.0, build(big.clone(), shown.clone(), label.clone()));
    app.advance(16.0);
    shown.set(false);
    app.advance(16.0);
    // While hidden: a child grows and the text changes.
    big.set(true);
    label.set(String::from("Page 3, much longer"));
    app.advance(16.0);
    shown.set(true);
    app.advance(16.0);
    let (row, below) = (app.bounds(Ids::Row), app.bounds(Ids::Below));
    let fresh = Harness::rx(300.0, 300.0, build(HostCell::new(true).clone(), HostCell::new(true).clone(), HostCell::new(String::from("Page 3, much longer")).clone()));
    let (frow, fbelow) = (fresh.bounds(Ids::Row), fresh.bounds(Ids::Below));
    assert_eq!((row.height, below.y), (frow.height, fbelow.y), "after showing: row {row:?} below {below:?}; a fresh layout: row {frow:?} below {fbelow:?}");
}

/// A region (a button's icon slot) keeps a zero-size anchor in its parent.
/// Hiding and showing an ancestor (leaving a page and coming back) leaves
/// the anchor out of the layout: no gap is spent on it.
#[test]
fn anchors_take_no_gap_after_an_ancestor_shows_again() {
    fn build(shown: HostCell<bool>) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> {
        move |_| column().size_full()
        .child(column().style_with(move |cx, s| if shown.get(cx) { s } else { s.hidden() })
            .child(row().id(Ids::Row).gap_2()
                .child(show(|_| Some(())).then(|_| column().w(px(16.0)).h(px(16.0)).into()))
                .child(column().id(Ids::Grow).w(px(30.0)).h(px(16.0)))))
            .into()
    }
    let shown = HostCell::new(true);
    let mut app = Harness::rx(300.0, 300.0, build(shown.clone()));
    app.advance(16.0);
    let first = app.bounds(Ids::Grow);
    shown.set(false);
    app.advance(16.0);
    shown.set(true);
    app.advance(16.0);
    assert_eq!(app.bounds(Ids::Grow), first);
    assert_eq!(app.bounds(Ids::Grow).x - app.bounds(Ids::Row).x, 16.0 + 8.0);
}
