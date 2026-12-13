//! Gap rules (`docs/history/STYLING.md` §5a): lines between a grid's tracks, broken
//! around spanning items unless full, and between a stack's items. Every
//! frame is checked against a full repaint.

use craft_ui::render::PaintOp;
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

const RED: u32 = 0xff0000;
const BLUE: u32 = 0x0000ff;

/// The rules' `(x, y, width, height)` in paint order, by color.
fn rules(app: &mut WebApp, color: u32) -> Vec<(f32, f32, f32, f32)> {
    let want = rgb(color);
    app.harness().paint().ops.iter().filter_map(|op| match op {
        PaintOp::Quad { bounds, background: Some(craft_ui::style::Background::Solid(c)), .. } if *c == want =>
            Some((bounds.x, bounds.y, bounds.width, bounds.height)),
        _ => None,
    }).collect()
}

fn ruled_grid(span: bool) -> WebApp {
    let mut app = WebApp::rx(400.0, 300.0, move |_| {
        grid()
            .w(px(320.0))
            .gap(Axes::BOTH, px(10.0))
            .grid_cols(3)
            .column_rules(GapRule::new(2.0).color(rgb(RED)))
            .row_rules(GapRule::new(2.0).color(rgb(BLUE)).inset(5.0))
            .item(column().h(px(20.0)), |it| it.when(span, |it| it.col_span(2)))
            .children((0..4).map(|_| column().h(px(20.0))))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    app
}

#[test]
fn grid_rules_follow_the_tracks_and_break_around_spans() {
    // 300 for three columns of 100; rows 20 high with a 10 gap.
    // Row 0: a span over columns 0-1, so the first column rule skips it.
    let mut app = ruled_grid(true);
    assert_eq!(rules(&mut app, RED), [(104.0, 30.0, 2.0, 20.0), (214.0, 0.0, 2.0, 50.0)]);
    // Row rules between rows 0 and 1, inset 5 at each end.
    assert_eq!(rules(&mut app, BLUE), [(5.0, 24.0, 310.0, 2.0)]);
    // Without the span the first column rule runs the whole height.
    let mut app = ruled_grid(false);
    assert_eq!(rules(&mut app, RED), [(104.0, 0.0, 2.0, 50.0), (214.0, 0.0, 2.0, 50.0)]);
}

#[test]
fn full_rules_cross_spans_and_stack_rules_sit_between_items() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        column()
            .child(
                grid().w(px(320.0)).gap(Axes::BOTH, px(10.0)).grid_cols(3)
                    .column_rules(GapRule::new(2.0).color(rgb(RED)).full())
                    .item(column().h(px(20.0)), |it| it.col_span(3)),
            )
            .child(
                row().items_center().gap(Axes::BOTH, px(20.0)).h(px(30.0)).column_rules(GapRule::new(4.0).color(rgb(BLUE)))
                    .children((0..3).map(|_| column().w(px(40.0)).h(px(10.0)))),
            )
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    assert_eq!(rules(&mut app, RED), [(104.0, 0.0, 2.0, 20.0), (214.0, 0.0, 2.0, 20.0)], "full rules cross the span");
    // Items at 0, 60 and 120, 40 wide: rules at 50 and 110, across the row.
    assert_eq!(rules(&mut app, BLUE), [(48.0, 20.0, 4.0, 30.0), (108.0, 20.0, 4.0, 30.0)]);
}

#[test]
fn rules_repaint_when_children_change() {
    let mut app = WebApp::rx(400.0, 300.0, |cx| {
        let more = cx.input(false);
        grid()
            .w(px(320.0))
            .gap(Axes::BOTH, px(10.0))
            .grid_cols(3)
            .row_rules(GapRule::new(2.0).color(rgb(BLUE)))
            .child(column().h(px(20.0)).on(Click, move |cx, _| cx[more] = !cx[more]))
            .children((0..2).map(|_| column().h(px(20.0))))
            .child(show(move |cx| cx[more]).then(|_| column().h(px(20.0)).into()))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    assert!(rules(&mut app, BLUE).is_empty(), "one row: no row rule");
    app.harness().click((50.0, 10.0));
    app.frame(16.0);
    assert_eq!(rules(&mut app, BLUE), [(0.0, 24.0, 320.0, 2.0)], "a second row brings a rule");
    app.harness().click((50.0, 10.0));
    app.frame(32.0);
    assert!(rules(&mut app, BLUE).is_empty(), "and its removal takes it away");
}
