//! Concentric corners (`GEOMETRY.md` §3.1): an element's corners follow its
//! nearest rounded ancestor's, `R − max(dx, dy)` per corner, and keep
//! following when the ancestor's radius or the insets change. Painting
//! only: layout is unchanged. Every frame here is checked against a full
//! repaint, so a radius left stale fails.

use craft_ui::render::PaintOp;
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Card,
    Image,
}
impl Names<kind::Id> for Ids {}

/// The corner radii `id`'s background is painted with.
fn painted_radii(app: &mut WebApp, id: Ids) -> [f32; 4] {
    let b = app.harness().bounds(id);
    let scene = app.harness().paint();
    scene
        .ops
        .iter()
        .find_map(|op| match op {
            PaintOp::Quad { bounds, radius, background: Some(_), .. } if (bounds.x - b.x).abs() < 0.01 && (bounds.y - b.y).abs() < 0.01 && (bounds.width - b.width).abs() < 0.01 => Some(*radius),
            _ => None,
        })
        .expect("a painted quad")
}

#[test]
fn an_inner_box_follows_its_cards_corners() {
    let padding = HostCell::new(8.0f32);
    let radius = HostCell::new(24.0f32);
    let (p, r) = (padding.clone(), radius.clone());
    let mut app = WebApp::rx(400.0, 300.0, move |_| {
        column()
            .child(
                column()
                    .id(Ids::Card)
                    .w(px(200.0))
                    .h(px(120.0))
                    .bg(rgb(0xffffff))
                    .style_with(move |cx, s| s.p(px(p.get(cx))).rounded(px(r.get(cx))))
                    .child(column().id(Ids::Image).size_full().bg(rgb(0x3366ff)).rounded_concentric()),
            )
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    assert_eq!(painted_radii(&mut app, Ids::Image), [16.0; 4], "24 px corners, 8 px in: 16 px");
    padding.set(12.0);
    app.frame(16.0);
    assert_eq!(painted_radii(&mut app, Ids::Image), [12.0; 4], "more padding: smaller corners");
    // The card's radius changes nothing in layout; the image still follows.
    radius.set(40.0);
    app.frame(32.0);
    assert_eq!(painted_radii(&mut app, Ids::Image), [28.0; 4]);
    padding.set(48.0);
    app.frame(48.0);
    assert_eq!(painted_radii(&mut app, Ids::Image), [0.0; 4], "farther in than the radius: square");
}

#[test]
fn unequal_insets_and_right_to_left_use_each_corners_own_insets() {
    let mut app = WebApp::rx(400.0, 300.0, move |_| {
        column()
            .dir(Dir::Rtl)
            .child(
                column()
                    .id(Ids::Card)
                    .w(px(200.0))
                    .h(px(120.0))
                    .bg(rgb(0xffffff))
                    .rounded(px(24.0))
                    .pt(px(4.0))
                    .pl(px(10.0))
                    .pr(px(2.0))
                    .pb(px(6.0))
                    .child(column().id(Ids::Image).size_full().bg(rgb(0x3366ff)).rounded_concentric()),
            )
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    let card = app.harness().bounds(Ids::Card);
    let image = app.harness().bounds(Ids::Image);
    let (left, right) = (image.x - card.x, card.right() - image.right());
    let (top, bottom) = (image.y - card.y, card.bottom() - image.bottom());
    let expect = [24.0 - left.max(top), 24.0 - right.max(top), 24.0 - right.max(bottom), 24.0 - left.max(bottom)].map(|r: f32| r.max(0.0));
    assert_eq!(painted_radii(&mut app, Ids::Image), expect, "insets left {left} right {right} top {top} bottom {bottom}");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Dots {
    Avatar,
    Dot,
}
impl Names<kind::Id> for Dots {}

/// An overlay anchored to a point of its trigger's outline sits on the
/// outline, not on the bounding box's corner: a status dot on a circular
/// avatar is on the circle, at any size.
#[test]
fn outline_placements_sit_on_the_triggers_outline() {
    for size in [32.0f32, 48.0, 64.0] {
        let app = Harness::rx(400.0, 300.0, move |cx| {
            let avatar = cx.node_ref();
            column()
                .p_8()
                .child(column().id(Dots::Avatar).w(px(size)).h(px(size)).rounded_full().bg(rgb(0x7c3aed)).node_ref(avatar))
                .child(portal(column().id(Dots::Dot).w(px(10.0)).h(px(10.0)).rounded_full().bg(rgb(0x22c55e)).place(At::anchored(avatar, Placement::OutlineBottomRight))))
                .into()
        });
        let avatar = app.bounds(Dots::Avatar);
        let dot = app.bounds(Dots::Dot);
        let r = size / 2.0;
        let on_circle = (avatar.x + r + r * core::f32::consts::FRAC_1_SQRT_2, avatar.y + r + r * core::f32::consts::FRAC_1_SQRT_2);
        let centre = (dot.x + 5.0, dot.y + 5.0);
        // Positions are whole pixels: within half a pixel of the circle.
        assert!((centre.0 - on_circle.0).abs() <= 0.5 && (centre.1 - on_circle.1).abs() <= 0.5, "size {size}: dot centre {centre:?}, outline point {on_circle:?}");
        // The bounding box's corner is well away from it.
        assert!(avatar.right() - centre.0 > r * 0.25);
    }
}
