//! Placement, exposure and content changes are separate causes of damage.
use craft_ui::prelude::*;
use craft_ui::render::Composite;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    Next,
}
impl Names<kind::Id> for Part {}

#[test]
fn changing_a_scroll_clip_recomposites_only_the_exposed_strip() {
    craft_ui::debug::set_compositing(true);
    for cut in [false, true] {
        craft_ui::debug::set_clips_cut(cut);
        let mut app = WebApp::rx(480., 300., |cx| {
            let wide = cx.input(false);
            let list = column()
                .scroll_y()
                .h(px(160.))
                .flex_shrink_0()
                .style_with(move |cx, s| s.w(px(if cx[wide] { 204. } else { 200. })))
                .children((0..30).map(|i| {
                    row()
                        .w(px(180.))
                        .h(px(32.))
                        .flex_shrink_0()
                        .child(Text::data(format!("Stable row {i}")))
                }));
            column()
                .size_full()
                .bg(rgb(0xffffff))
                .child(
                    div()
                        .id(Part::Next)
                        .h(px(40.))
                        .on(Click, move |cx, _| cx[wide] = !cx[wide]),
                )
                .child(list)
                .into()
        });
        app.check_frames();
        let (first, _) = app.frame_passes(0.).unwrap();
        assert_eq!(first.layers.len(), 1);
        for time in [16., 32.] {
            app.harness().click(Part::Next);
            let (frame, _) = app.frame_passes(time).unwrap();
            let list = &frame.layers[0];
            assert_eq!(first.layers[0].id, list.id);
            assert_eq!(first.layers[0].tiles, list.tiles);
            assert!(list.damage.is_empty(), "rerasterized {:?}", list.damage);
            assert!(!frame.composite.is_empty());
            assert!(
                frame.composite.iter().all(|r| r.x0 >= 200 && r.x1 <= 204),
                "composited {:?} with root damage {:?}",
                frame.composite,
                frame.damage
            );
        }
    }
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn translating_an_overlay_across_a_tile_edge_keeps_its_raster() {
    craft_ui::debug::set_compositing(true);
    craft_ui::debug::set_clips_cut(true);
    for scale in [1., 1.25, 1.5] {
        let mut app = WebApp::rx(620., 320., |cx| {
            let step = cx.input(0usize);
            let overlay = column()
                .w(px(52.))
                .h(px(60.))
                .place(At::overlay_with(move |cx, at| {
                    at.top(px(50.)).left(px([216., 300., 312., 216., 220.][cx[step]]))
                }))
                .child(
                    div()
                        .w(px(40.))
                        .h(px(40.))
                        .rounded_lg()
                        .style_with(move |cx, s| s.bg(if cx[step] == 4 { rgb(0x00ff00) } else { rgb(0x003366) })),
                );
            column()
                .size_full()
                .bg(rgb(0xffffff))
                .child(div().id(Part::Next).h(px(32.)).on(Click, move |cx, _| cx[step] += 1))
                .child(column().scroll_y().h(px(240.)).child(div().h(px(900.)).flex_shrink_0()))
                .child(overlay)
                .into()
        });
        app.set_pixel_scale(scale);
        app.check_frames();
        let (first, _) = app.frame_passes(0.).unwrap();
        assert_eq!(first.layers.len(), 2);
        let initial = &first.layers[1];
        assert!(!initial.tiles.is_empty());
        for (time, dx) in [(16., 84.), (32., 96.), (48., 0.), (64., 4.)] {
            app.harness().click(Part::Next);
            let (frame, _) = app.frame_passes(time).unwrap();
            let layer = &frame.layers[1];
            assert_eq!(layer.id, initial.id);
            assert_eq!(layer.offset.0, initial.offset.0 + (dx * scale) as i32);
            assert_eq!(layer.tiles, initial.tiles);
            assert_eq!(
                layer.passes.is_empty(),
                time != 64.,
                "scale {scale}, t {time}, damage {:?}",
                layer.damage
            );
            assert!(!frame.composite.is_empty());
        }
    }
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn a_solid_effect_recomposites_when_only_its_color_changes() {
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(380., 240., |cx| {
        let step = cx.input(0usize);
        column()
            .size_full()
            .bg(rgb(0xffffff))
            .child(div().id(Part::Next).h(px(40.)).on(Click, move |cx, _| cx[step] += 1))
            .child(div().h(px(40.)).w(px(140.)).style_with(move |cx, s| {
                s.bg(if cx[step] == 2 { rgb(0x008800) } else { rgb(0x990000) })
                    .opacity(if cx[step] == 0 { 1. } else { 0.5 })
            }))
            .into()
    });
    app.check_frames();
    app.frame(0.);
    for time in [16., 32.] {
        app.harness().click(Part::Next);
        let (frame, _) = app.frame_passes(time).unwrap();
        assert!(matches!(frame.layers[0].composite, Composite::Solid { .. }));
        assert!(frame.layers[0].tiles.is_empty());
        assert!(
            frame
                .composite
                .iter()
                .any(|r| r.x0 <= 32 && r.x1 > 32 && r.y0 <= 60 && r.y1 > 60)
        );
    }
    craft_ui::debug::set_compositing(false);
}

#[test]
fn a_rectangular_clip_preserves_the_overlap_and_still_paints_simultaneous_edits() {
    for cut in [false, true] {
        craft_ui::debug::set_clips_cut(cut);
        let mut app = WebApp::rx(460., 260., |cx| {
            let step = cx.input(0usize);
            let viewport = row()
                .h(px(112.))
                .overflow_hidden()
                .flex_shrink_0()
                .style_with(move |cx, s| s.w(px([212., 208., 212., 208.][cx[step]])))
                .child(
                    div()
                        .w(px(60.))
                        .h(px(96.))
                        .flex_shrink_0()
                        .style_with(move |cx, s| s.bg(rgb(if cx[step] == 3 { 0x229900 } else { 0x003366 }))),
                )
                .child(div().w(px(300.)).h(px(96.)).flex_shrink_0().bg(rgb(0x990000)));
            column()
                .size_full()
                .child(div().id(Part::Next).h(px(40.)).on(Click, move |cx, _| cx[step] += 1))
                .child(viewport)
                .into()
        });
        app.check_frames();
        app.frame(0.);
        for time in [16., 32., 48.] {
            app.harness().click(Part::Next);
            let (frame, _) = app.frame_passes(time).unwrap();
            assert!(
                frame.damage.iter().any(|r| r.x0 <= 210 && r.x1 > 210),
                "missing clip exposure"
            );
            let painted_center = frame
                .damage
                .iter()
                .any(|r| r.x0 <= 30 && r.x1 > 30 && r.y0 <= 60 && r.y1 > 60);
            assert_eq!(
                painted_center,
                time == 48.,
                "damage {:?}, time {time}, cut {cut}",
                frame.damage
            );
        }
    }
    craft_ui::debug::set_clips_cut(false);
}

#[test]
fn reflow_evicts_speculative_tiles_and_next_scroll_repaints_them() {
    craft_ui::debug::set_compositing(true);
    for cut in [false, true] {
        craft_ui::debug::set_clips_cut(cut);
        let mut app = WebApp::rx(620., 480., |cx| {
            let wide = cx.input(false);
            let list = column()
                .scroll_y()
                .h(px(440.))
                .flex_shrink_0()
                .style_with(move |cx, s| s.w(px(if cx[wide] { 406. } else { 400. })))
                .children((0..48).map(|i| {
                    row()
                        .h(px(44.))
                        .flex_shrink_0()
                        .rounded_md()
                        .bg(rgb(0x112233))
                        .child(Text::data(format!("Resizing row {i}")))
                }));
            column()
                .size_full()
                .bg(rgb(0xffffff))
                .child(
                    div()
                        .id(Part::Next)
                        .h(px(40.))
                        .on(Click, move |cx, _| cx[wide] = !cx[wide]),
                )
                .child(list)
                .into()
        });
        app.check_frames();
        let (first, _) = app.frame_passes(0.).unwrap();
        assert!(first.layers[0].tiles.iter().any(|&(_, y)| y >= 2));
        app.harness().click(Part::Next);
        let (resized, _) = app.frame_passes(16.).unwrap();
        let list = &resized.layers[0];
        if cut {
            assert_eq!(
                list.tiles, first.layers[0].tiles,
                "antialiasing needs stable backing bounds"
            );
        } else {
            assert!(list.evict.iter().any(|&(_, y)| y >= 2));
            assert!(list.tiles.iter().all(|&(_, y)| y < 2));
            assert!(list.damage.iter().all(|r| r.y1 <= 512));
        }
        app.wheel(130., 160., 0., 148., Default::default());
        let (scroll, _) = app.frame_passes(32.).unwrap();
        assert!(scroll.layers[0].tiles.iter().any(|&(_, y)| y >= 2));
        if !cut {
            assert!(scroll.layers[0].damage.iter().any(|r| r.y1 > 512));
        }
    }
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn widening_past_the_backdrop_paints_newly_flat_children() {
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(420., 260., |cx| {
        let wide = cx.input(false);
        let list = column()
            .scroll_y()
            .h(px(160.))
            .flex_shrink_0()
            .place(At::overlay(|a| a.left(px(0.)).top(px(40.))))
            .style_with(move |cx, s| s.w(px(if cx[wide] { 240. } else { 200. })))
            .child(div().w(px(300.)).h(px(540.)).flex_shrink_0().bg(rgb(0x556677)));
        column()
            .size_full()
            .bg(rgb(0xffffff))
            .child(
                div()
                    .id(Part::Next)
                    .h(px(40.))
                    .on(Click, move |cx, _| cx[wide] = !cx[wide]),
            )
            .child(div().w(px(216.)).h(px(180.)).bg(rgb(0x002233)))
            .child(list)
            .into()
    });
    app.check_frames();
    let (first, _) = app.frame_passes(0.).unwrap();
    assert_eq!(first.layers.len(), 1);
    app.harness().click(Part::Next);
    let (demoted, _) = app.frame_passes(16.).unwrap();
    assert!(demoted.layers.is_empty());
    assert!(
        demoted
            .damage
            .iter()
            .any(|r| r.x0 <= 235 && r.x1 > 235 && r.y0 <= 90 && r.y1 > 90)
    );
    app.harness().click(Part::Next);
    let (restored, _) = app.frame_passes(32.).unwrap();
    assert_eq!(restored.layers.len(), 1);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn an_overlay_entering_from_negative_coordinates_rebuilds_its_missing_pixels() {
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(420., 320., |cx| {
        let step = cx.input(0usize);
        let overlay = column()
            .w(px(52.))
            .h(px(60.))
            .place(At::overlay_with(move |cx, at| {
                at.top(px(50.)).left(px([-12., 24., 32.][cx[step]]))
            }))
            .child(div().w(px(40.)).h(px(40.)).rounded_lg().bg(rgb(0x003366)));
        column()
            .size_full()
            .bg(rgb(0xffffff))
            .child(div().id(Part::Next).h(px(32.)).on(Click, move |cx, _| cx[step] += 1))
            .child(column().scroll_y().h(px(240.)).child(div().h(px(900.)).flex_shrink_0()))
            .child(overlay)
            .into()
    });
    app.check_frames();
    let (first, _) = app.frame_passes(0.).unwrap();
    assert_eq!(first.layers.len(), 2);
    app.harness().click(Part::Next);
    let (entered, _) = app.frame_passes(16.).unwrap();
    let mark = &entered.layers[1];
    assert_eq!(mark.offset, (0, 0));
    assert!(
        mark.damage
            .iter()
            .any(|r| r.x0 <= 28 && r.x1 > 28 && r.y0 <= 70 && r.y1 > 70)
    );
    app.harness().click(Part::Next);
    let (moved, _) = app.frame_passes(32.).unwrap();
    assert_eq!(moved.layers[1].offset, (8, 0));
    assert!(moved.layers[1].damage.is_empty());
    craft_ui::debug::set_compositing(false);
}

#[test]
fn a_shrinking_clip_replays_the_antialiased_shape_it_cuts() {
    craft_ui::debug::set_clips_cut(true);
    let mut app = WebApp::rx(420., 240., |cx| {
        let small = cx.input(false);
        let body = row()
            .overflow_hidden()
            .h(px(80.))
            .style_with(move |cx, s| s.w(px(if cx[small] { 199. } else { 200. })))
            .child(
                div()
                    .w(px(208.))
                    .h(px(64.))
                    .flex_shrink_0()
                    .rounded_2xl()
                    .bg(rgb(0x00aa66)),
            );
        column()
            .size_full()
            .child(div().id(Part::Next).h(px(40.)).on(Click, move |cx, _| cx[small] = true))
            .child(body)
            .into()
    });
    app.check_frames();
    app.frame(0.);
    app.harness().click(Part::Next);
    let (frame, _) = app.frame_passes(16.).unwrap();
    assert!(
        frame
            .damage
            .iter()
            .any(|r| r.x0 <= 1 && r.x1 >= 199 && r.y0 <= 40 && r.y1 >= 104)
    );
    craft_ui::debug::set_clips_cut(false);
}
