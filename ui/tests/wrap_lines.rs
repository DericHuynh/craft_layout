//! Phase H (`STYLING.md` §4.3.4): per-line wrap control. `flex_wrap_balance`
//! makes lines of similar length; `wrap_last_line` arranges an incomplete
//! last line on its own.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Item(u8),
}
impl IdKey for Ids {}

fn items<'a>(row: Div<'a>, n: u8) -> View<'a> {
    (0..n).fold(row, |row, i| row.child(column().id(Ids::Item(i)).w(px(30.0)).h(px(10.0)))).into_view()
}

fn tops(app: &Harness, n: u8) -> Vec<f32> {
    (0..n).map(|i| app.bounds(Ids::Item(i)).y).collect()
}

#[test]
fn balanced_wraps_make_lines_of_similar_length() {
    let (_root, ()) = root(|cx| {
        let app = Harness::mount(cx, 400.0, 200.0, items(row().items_center().flex_wrap().w(px(100.0)), 4));
        assert_eq!(tops(&app, 4), [0.0, 0.0, 0.0, 10.0], "greedy: three, then one");
    });
    let (_root, ()) = root(|cx| {
        let app = Harness::mount(cx, 400.0, 200.0, items(row().items_center().flex_wrap_balance().w(px(100.0)), 4));
        assert_eq!(tops(&app, 4), [0.0, 0.0, 10.0, 10.0], "balanced: two and two");
    });
}

#[test]
fn a_wraps_last_line_can_start_where_a_grid_row_would() {
    let (_root, ()) = root(|cx| {
        let app = Harness::mount(cx, 400.0, 200.0, items(row().items_center().flex_wrap().justify_center().w(px(100.0)), 5));
        assert_eq!(app.bounds(Ids::Item(3)).x, 20.0, "centered like the others");
    });
    let (_root, ()) = root(|cx| {
        let app = Harness::mount(cx, 400.0, 200.0, items(row().items_center().flex_wrap().justify_center().wrap_last_line(LastLine::Start).w(px(100.0)), 5));
        assert_eq!(app.bounds(Ids::Item(0)).x, 5.0, "the first line stays centered");
        assert_eq!(app.bounds(Ids::Item(3)).x, 0.0, "the last line starts at the start");
    });
}
