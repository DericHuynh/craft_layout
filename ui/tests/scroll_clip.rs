//! A scroll container clips its children to its padding box (CSS
//! `overflow`): scrolled content never paints over its border or outside
//! its inner rounded corners, and it scrolls fully clear of the border.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { List, Last }
impl Names<kind::Id> for Ids {}

fn app() -> Harness {
    Harness::rx(300.0, 300.0, |_| column().p_4()
        .child(column().id(Ids::List).h(px(120.0)).border_4().border_color(Sides::ALL, rgb(0x0000ff)).rounded(px(16.0)).overflow_y_scroll()
            .children((0..10).map(|i| {
                let row = row().h(px(40.0)).bg(rgb(0xff0000));
                if i == 9 { row.id(Ids::Last) } else { row }
            })))
        .into())
}

#[test]
fn scrolled_rows_stay_inside_the_border() {
    let mut app = app();
    app.scroll(Ids::List, 55.0);
    let scene = app.paint();
    // Every clip pushed for the list's rows is its padding box.
    let list = app.bounds(Ids::List);
    let clip = scene.ops.iter().find_map(|op| match op {
        craft_ui::render::PaintOp::PushClip { bounds, radius, .. } if (bounds.width - (list.width - 8.0)).abs() < 0.01 => Some((*bounds, *radius)),
        _ => None,
    }).expect("the list clips its rows to its padding box");
    assert!((clip.0.x - (list.x + 4.0)).abs() < 0.01 && (clip.0.y - (list.y + 4.0)).abs() < 0.01 && (clip.0.height - (list.height - 8.0)).abs() < 0.01, "{clip:?} inside {list:?}");
    assert_eq!(clip.1, [12.0; 4], "inner corners: the radius less the border");
}

#[test]
fn the_last_row_scrolls_clear_of_the_bottom_border() {
    let mut app = app();
    app.scroll(Ids::List, 10_000.0);
    let list = app.bounds(Ids::List);
    let last = app.bounds(Ids::Last);
    assert!((last.bottom() - (list.bottom() - 4.0)).abs() < 0.5, "the last row ends at the padding box's bottom: {last:?} in {list:?}");
}
