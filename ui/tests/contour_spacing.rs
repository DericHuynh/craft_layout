//! Contour spacing (`SequenceStyle::contour_spacing`, `GEOMETRY.md` §5): a
//! row measures its gaps between its children's rounded shapes. Every frame
//! is checked against a full repaint.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Big, Small }
impl Names<kind::Id> for Ids {}

#[test]
fn a_small_badge_nestles_into_a_round_avatars_curve() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        row().gap(Axes::BOTH, px(10.0)).contour_spacing().items_start()
            .child(column().id(Ids::Big).w(px(80.0)).h(px(80.0)).rounded_full().bg(rgb(0x6366f1)))
            .child(column().id(Ids::Small).w(px(20.0)).h(px(20.0)).rounded_full().bg(rgb(0xf43f5e)))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let big = app.harness().bounds(Ids::Big);
    let small = app.harness().bounds(Ids::Small);
    let round = craft_flat::geometry::Outline::Rounded([9999 * craft_flat::PX; 4]);
    let len = |v: f32| craft_flat::declare::Lu::from_px(v as f64).units();
    let expected = craft_flat::geometry::contour_start(round, [[len(big.x), len(big.right())], [len(big.y), len(big.bottom())]], round,
        [[len(big.right() + 10.0), len(big.right() + 30.0)], [len(small.y), len(small.bottom())]], true, None) as f32 / craft_flat::PX as f32;
    assert!(expected < big.right() + 10.0, "it moves back: {expected}");
    assert!((small.x - expected).abs() < 0.51, "{small:?} vs {expected}");
    // The shapes keep the gap.
    let (dx, dy) = (small.x + 10.0 - (big.x + 40.0), small.y + 10.0 - (big.y + 40.0));
    assert!((dx * dx + dy * dy).sqrt() >= 60.0 - 0.75);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Stack { Row, Last }
impl Names<kind::Id> for Stack {}

/// A content-sized row of avatars with contour spacing hugs their contour
/// advances (`GEOMETRY.md` §5): it ends at its last avatar, with no room
/// left over from the gaps its avatars nestle into.
#[test]
fn a_hugging_avatar_row_ends_at_its_last_avatar() {
    let mut app = WebApp::rx(400.0, 200.0, |_| {
        column().items_start()
            .child(row().id(Stack::Row).gap(Axes::BOTH, px(6.0)).contour_spacing().items_start().p(px(2.0)).bg(rgb(0xe2e8f0))
                .child(column().w(px(48.0)).h(px(48.0)).rounded_full().bg(rgb(0x6366f1)))
                .child(column().w(px(16.0)).h(px(16.0)).rounded_full().bg(rgb(0xf43f5e)))
                .child(column().id(Stack::Last).w(px(32.0)).h(px(32.0)).rounded_full().bg(rgb(0x22c55e))))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let (row, last) = (app.harness().bounds(Stack::Row), app.harness().bounds(Stack::Last));
    assert!((row.right() - 2.0 - last.right()).abs() < 0.51, "{row:?} ends at {last:?}");
    assert!(row.width < 2.0 + 48.0 + 6.0 + 16.0 + 6.0 + 32.0 + 2.0 - 2.0, "narrower than box spacing: {row:?}");
}
