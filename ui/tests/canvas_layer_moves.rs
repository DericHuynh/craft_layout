//! A changed clip or screen position need not change any cached layer pixels.
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part { Change, Label }
impl Names<kind::Id> for Part {}

#[test]
fn moving_a_scroller_and_its_nested_list_reuses_both_tile_sets() {
    craft_ui::debug::set_compositing(true);
    craft_ui::debug::set_clips_cut(true);
    for scale in [1., 1.25, 1.5] {
        let mut app = WebApp::rx(620., 300., |cx| {
            let moved = cx.input(false);
            let spacer = div().id(Part::Change).h(px(40.)).on(Click, move |cx, _| cx[moved] = !cx[moved])
                .style_with(move |cx, s| s.w(px(if cx[moved] { 111. } else { 76. })));
            let list = column().w(px(240.)).h(px(120.)).flex_shrink_0().scroll_y().bg(rgb(0xffffff))
                .children((0..20).map(|i| row().h(px(32.)).flex_shrink_0().child(Text::data(format!("Row {i}")))));
            let outer = column().w(px(320.)).h(px(220.)).scroll_y().bg(rgb(0xeeeeee))
                .child(row().h(px(40.)).flex_shrink_0().child(Text::untranslated("Projects")))
                .child(list)
                .child(div().h(px(400.)).flex_shrink_0());
            row().size_full().child(spacer).child(outer).into()
        });
        app.set_pixel_scale(scale);
        app.check_frames();
        let (first, _) = app.frame_passes(0.).unwrap();
        assert_eq!(first.layers.len(), 2);
        assert!(first.layers.iter().all(|l| !l.tiles.is_empty() && !l.passes.is_empty()));
        // Both layers have a nonzero scroll offset before their parent moves.
        app.wheel(96., 10., 0., 12., Default::default());
        app.wheel(96., 80., 0., 24., Default::default());
        let (mut previous, _) = app.frame_passes(16.).unwrap();
        assert_eq!(previous.layers.len(), 2);
        for (i, dy) in [12., 36.].into_iter().enumerate() {
            assert_eq!(first.layers[i].offset.1 - previous.layers[i].offset.1, (dy * scale) as i32);
        }
        let delta = (111. * scale).round() as i32 - (76. * scale).round() as i32;
        for (time, shift) in [(32., delta), (48., -delta)] {
            app.harness().click(Part::Change);
            let (frame, _) = app.frame_passes(time).unwrap();
            assert_eq!(frame.layers.len(), 2, "scale {scale} at time {time}");
            assert!(!frame.composite.is_empty());
            for (old, new) in previous.layers.iter().zip(&frame.layers) {
                assert_eq!(new.id, old.id);
                assert_eq!(new.clip.x0 - old.clip.x0, shift);
                assert_eq!(new.offset, (old.offset.0 + shift, old.offset.1));
                assert_eq!(new.tiles, old.tiles);
                assert!(new.evict.is_empty());
                assert!(new.damage.is_empty() && new.passes.is_empty(),
                    "scale {scale}, layer {} was rerasterized: {:?}", new.id, new.damage);
            }
            previous = frame;
        }
    }
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn resizing_a_clipped_leaf_repaints_only_when_glyphs_change() {
    craft_ui::debug::set_compositing(true);
    craft_ui::debug::set_clips_cut(true);
    let mut app = WebApp::rx(360., 180., |cx| {
        let step = cx.input(0usize);
        let text = label(Text::untranslated("Project settings")).id(Part::Label)
            .text_no_wrap().overflow_hidden().text_ellipsis()
            .style_with(move |cx, s| s.w(px([280., 268., 60., 280.][cx[step]])));
        column().size_full()
            .child(div().id(Part::Change).h(px(32.)).on(Click, move |cx, _| cx[step] += 1))
            .child(column().h(px(120.)).scroll_y().bg(rgb(0xffffff))
                .child(text).child(div().h(px(400.)).flex_shrink_0()))
            .into()
    });
    app.set_pixel_scale(1.25);
    app.check_frames();
    let (first, _) = app.frame_passes(0.).unwrap();
    let full = app.harness().paint().glyphs.ids;
    for (time, width) in [(16., 268.), (32., 60.), (48., 280.)] {
        app.harness().click(Part::Change);
        let (frame, _) = app.frame_passes(time).unwrap();
        assert_eq!(app.harness().bounds(Part::Label).width, width);
        let current = &frame.layers[0];
        assert_eq!(current.id, first.layers[0].id);
        let glyphs = app.harness().paint().glyphs.ids;
        if width == 60. {
            assert!(!glyphs.is_empty() && glyphs.len() < full.len());
            assert_ne!(glyphs.last(), full.last());
        } else {
            assert_eq!(glyphs, full);
        }
        assert_eq!(current.damage.is_empty(), width == 268., "width {width}: {:?}", current.damage);
    }
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn a_moved_scroller_repaints_flat_when_demoted_then_updates_sleeping_tiles() {
    craft_ui::debug::set_compositing(true);
    craft_ui::debug::set_clips_cut(true);
    let mut app = WebApp::rx(520., 260., |cx| {
        let step = cx.input(0usize);
        let spacer = div().id(Part::Change).h(px(40.)).on(Click, move |cx, _| cx[step] += 1)
            .style_with(move |cx, s| s.w(px([48., 80., 96., 64.][cx[step]])));
        let pane = column().w(px(260.)).h(px(180.)).scroll_y().bg(rgb(0xffffff))
            .style_with(move |cx, s| if matches!(cx[step], 1 | 2) { s.rounded_lg() } else { s })
            .child(row().h(px(40.)).overflow_hidden().flex_shrink_0()
                .child(text(move |cx| Text::data(if cx[step] < 2 { "Old" } else { "New" }))))
            .child(div().h(px(400.)).flex_shrink_0());
        row().size_full().child(spacer).child(pane).into()
    });
    app.set_pixel_scale(1.25);
    app.check_frames();
    let (first, _) = app.frame_passes(0.).unwrap();
    assert_eq!(first.layers.len(), 1);
    for time in [16., 32.] {
        app.harness().click(Part::Change);
        let (flat, _) = app.frame_passes(time).unwrap();
        assert!(flat.layers.is_empty());
        assert!(flat.passes.iter().any(|p| !p.glyphs.is_empty()));
    }
    app.harness().click(Part::Change);
    let (restored, _) = app.frame_passes(48.).unwrap();
    assert_eq!(restored.layers[0].id, first.layers[0].id);
    assert!(restored.layers[0].passes.iter().any(|p| !p.glyphs.is_empty()));
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn hiding_an_offset_subtree_while_asleep_clears_the_entire_old_ink() {
    craft_ui::debug::set_compositing(true);
    for clips_cut in [false, true] {
        craft_ui::debug::set_clips_cut(clips_cut);
        let mut app = WebApp::rx(400., 260., |cx| {
            let step = cx.input(0usize);
            let change = div().id(Part::Change).h(px(40.)).on(Click, move |cx, _| cx[step] += 1);
            // The child overflows an unclipped wrapper into the cached
            // part of the second tile beyond the viewport's right edge.
            let page = column().ml(px(80.)).w(px(160.)).h(px(60.)).flex_shrink_0()
                .style_with(move |cx, s| if cx[step] >= 2 { s.hidden() } else { s })
                .child(div().id(Part::Label).w(px(220.)).h(px(40.)).bg(rgb(0xcc4400)));
            let pane = column().w(px(260.)).h(px(180.)).scroll_y().bg(rgb(0xffffff))
                .style_with(move |cx, s| if matches!(cx[step], 1 | 2) { s.rounded_lg() } else { s })
                .child(page)
                .child(div().h(px(400.)).flex_shrink_0());
            column().size_full().child(change).child(pane).into()
        });
        app.check_frames();
        let (first, _) = app.frame_passes(0.).unwrap();
        assert_eq!(first.layers.len(), 1);
        assert!(first.layers[0].tiles.contains(&(1, 0)));
        assert_eq!(app.harness().bounds(Part::Label).right(), 300.);
        for time in [16., 32.] {
            app.harness().click(Part::Change);
            let (flat, _) = app.frame_passes(time).unwrap();
            assert!(flat.layers.is_empty());
        }
        app.harness().click(Part::Change);
        let (restored, _) = app.frame_passes(48.).unwrap();
        let layer = &restored.layers[0];
        assert_eq!(layer.id, first.layers[0].id);
        assert!(layer.damage.iter().any(|d| d.x0 <= 280 && 280 < d.x1 && d.y0 <= 20 && 20 < d.y1),
            "hidden descendant's old ink was retained: {:?}", layer.damage);
    }
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}
