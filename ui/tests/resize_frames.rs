//! A resized surface must receive a complete frame. The work counter
//! distinguishes replaying a cached segment from rebuilding it.
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[test]
fn a_blank_canvas_replays_unchanged_segments_but_scale_changes_rebuild_them() {
    let mut web = WebApp::rx(400., 400., |_| {
        column()
            .size_full()
            .child(column().w(px(160.)).h(px(360.)).children((0..12).map(|i| {
                row()
                    .h(px(28.))
                    .rounded_md()
                    .bg(rgb(0x223344))
                    .child(Text::data(format!("Fixed row {i}")))
            })))
            .into()
    });
    web.check_frames();
    let (first, _) = web.frame_passes(0.).unwrap();
    let initial = web.harness().work().painted;
    assert!(initial >= 24);
    // A host may clear its canvas even at the same logical size.
    for (time, width) in [(16., 420.), (32., 420.), (48., 400.)] {
        web.resize(width, 400.);
        let (frame, _) = web.frame_passes(time).unwrap();
        assert!(frame.full);
        assert!(frame.moves.is_empty());
        assert_eq!(frame.damage.len(), 1);
        assert_eq!(frame.damage[0].x1, width as i32);
        assert_eq!(frame.damage[0].y1, 400);
        // The background quad covers the new viewport. The fixed child
        // operations and their glyph positions must be identical.
        assert_eq!(frame.passes.len(), first.passes.len());
        assert_eq!(frame.ops(), first.ops());
        assert_eq!(frame.passes[0].glyphs, first.passes[0].glyphs);
        if width == 400. {
            assert_eq!(frame.passes, first.passes);
        }
        let work = web.harness().work();
        assert!(work.painted < initial / 2, "fixed rows rebuilt: {work:?}");
    }
    web.set_pixel_scale(1.25);
    web.resize(480., 420.);
    let (frame, _) = web.frame_passes(64.).unwrap();
    assert!(frame.full);
    assert_eq!(frame.damage[0].x1, 600);
    assert_eq!(frame.damage[0].y1, 525);
    assert!(web.harness().work().painted >= initial);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Part {
    Header,
    Far,
}
impl Names<kind::Id> for Part {}

#[test]
fn growing_the_viewport_wakes_culled_subtrees_and_honors_new_clips() {
    let mut web = WebApp::rx(200., 120., |cx| {
        let narrow = cx.window_below(500);
        column()
            .size_full()
            .overflow_hidden()
            .child(
                row()
                    .id(Part::Header)
                    .w(Length::Screen)
                    .h(px(36.))
                    .bg(rgb(0x224466))
                    .below(500, |s| s.bg(rgb(0x662244)))
                    .child(text(move |cx| Text::data(cx[narrow].to_string()))),
            )
            // Beyond the initial demand rectangle and its glyph margin.
            .child(
                column()
                    .id(Part::Far)
                    .place(At::overlay(|a| a.left(px(640.)).top(px(360.))))
                    .w(px(120.))
                    .h(px(48.))
                    .bg(rgb(0xff4400))
                    .child(Text::untranslated("Revealed")),
            )
            .into()
    });
    web.set_pixel_scale(1.25);
    web.check_frames();
    let (first, _) = web.frame_passes(0.).unwrap();
    for (time, width, height) in [
        (16., 820., 480.),
        (32., 680., 380.),
        (48., 200., 120.),
        (64., 820., 480.),
    ] {
        // Multiple events can be coalesced into a single paint.
        web.resize(360., 240.);
        web.resize(width, height);
        let (frame, _) = web.frame_passes(time).unwrap();
        assert!(frame.full);
        assert_eq!(web.harness().bounds(Part::Header).width, width);
        assert!(
            web.harness()
                .exists(if width < 500. { "true" } else { "false" })
        );
        if width == 820. {
            assert_eq!(web.harness().bounds(Part::Far).x, 640.);
            assert!(frame.ops() > first.ops());
        } else if width == 200. {
            assert_eq!(frame.passes, first.passes);
        }
    }
}

#[test]
fn alternating_labels_and_sparklines_restore_the_same_drawing() {
    use craft_ui::render::PaintOp;

    let mut web = WebApp::rx(320., 180., |cx| {
        let compact = cx.window_below(500);
        column()
            .size_full()
            .children((0..3).map(move |i| {
                row()
                    .h(px(48.))
                    .w_full()
                    .style_with(move |cx, s| {
                        if cx[compact] {
                            s
                        } else {
                            s.bg(rgb(0xeaf1ff)).rounded_md().overflow_hidden()
                        }
                    })
                    .paint(move |cx, canvas, bounds| {
                        if !cx[compact] {
                            canvas
                                .move_to(4., 40.)
                                .line_to(48., 24. + i as f32)
                                .line_to(bounds.width - 4., 36.)
                                .stroke(rgb(0x2255cc), 2.);
                        }
                    })
                    .child(text(move |cx| {
                        Text::data(if cx[compact] {
                            format!("#{i}")
                        } else {
                            format!("Release {i} activity over the last seven days")
                        })
                    }))
            }))
            .into()
    });
    web.check_frames();
    let draw = |web: &mut WebApp, time, width| {
        web.resize(width, 180.);
        let (frame, _) = web.frame_passes(time).unwrap();
        let scene = frame.passes.into_iter().next().unwrap();
        let paths = scene
            .ops
            .iter()
            .filter(|op| matches!(op, PaintOp::Path { .. }))
            .count();
        assert_eq!(paths, if width < 500. { 0 } else { 3 });
        scene
    };
    let compact = draw(&mut web, 0., 320.);
    let expanded = draw(&mut web, 16., 620.);
    assert!(!compact.glyphs.is_empty());
    assert!(expanded.glyphs.len() > compact.glyphs.len());
    // A previous row's paths, clips and glyph positions must never leak
    // into the next one, in either direction.
    assert_eq!(draw(&mut web, 32., 320.), compact);
    assert_eq!(draw(&mut web, 48., 620.), expanded);
}

#[test]
fn resizing_a_scaled_parent_repositions_fixed_descendants() {
    let mut web = WebApp::rx(320., 180., |_| {
        column()
            .size_full()
            .visual_scale(0.75)
            .child(
                row()
                    .w(px(96.))
                    .h(px(36.))
                    .bg(rgb(0x335577))
                    .child(Text::untranslated("Scaled")),
            )
            .into()
    });
    web.check_frames();
    let (first, _) = web.frame_passes(0.).unwrap();
    web.resize(520., 240.);
    let (larger, _) = web.frame_passes(16.).unwrap();
    assert_ne!(larger.passes, first.passes);
    web.resize(320., 180.);
    let (restored, _) = web.frame_passes(32.).unwrap();
    assert_eq!(restored.passes, first.passes);
}

#[test]
fn resizing_a_scrolled_layer_repaints_new_tiles_and_keeps_scrolling() {
    craft_ui::debug::set_compositing(true);
    craft_ui::debug::set_clips_cut(true);
    let mut web = WebApp::rx(320., 180., |_| {
        column()
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(0xf5f5f5))
            .children((0..36).map(|i| {
                row()
                    .flex_shrink_0()
                    .h(px(40.))
                    .child(Text::data(format!("Scroll row {i}")))
            }))
            .into()
    });
    web.set_pixel_scale(2.);
    web.check_frames();
    web.frame(0.);
    let mut now = 0.;
    let mut layered = false;
    for (width, height) in [(360., 280.), (320., 140.), (400., 520.)] {
        web.wheel(80., 80., 0., 160., Default::default());
        now += 16.;
        web.frame(now);
        web.resize(width, height);
        now += 16.;
        let (frame, _) = web.frame_passes(now).unwrap();
        assert!(frame.full && frame.composited);
        layered |= frame
            .layers
            .iter()
            .any(|l| !l.tiles.is_empty() && !l.passes.is_empty());
    }
    web.wheel(80., 80., 0., -90., Default::default());
    assert!(web.frame(now + 16.).is_some());
    assert!(layered, "at least one resize should draw scroll tiles");
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn scroll_tiles_stay_current_through_long_jumps_and_small_resizes() {
    craft_ui::debug::set_compositing(true);
    for clips_cut in [false, true] {
        craft_ui::debug::set_clips_cut(clips_cut);
        let mut web = WebApp::rx(280., 160., |_| {
            column()
                .size_full()
                .overflow_y_scroll()
                .bg(rgb(0xf5f5f5))
                .children((0..128).map(|i| {
                    row()
                        .flex_shrink_0()
                        .h(px(32.))
                        .child(Text::data(format!("List entry {i}")))
                }))
                .into()
        });
        web.set_pixel_scale(1.5);
        web.check_frames();
        web.frame(0.);
        let mut now = 0.;
        let mut previous = 0;
        let mut farthest = 0;
        for (step, delta) in [85., 180., 497., 920., 1300., -128., -1680., -1174.]
            .into_iter()
            .enumerate()
        {
            web.wheel(64., 64., 0., delta, Default::default());
            now += 16.;
            web.frame(now);
            for change in [0., 1., 2., 1.] {
                web.resize(280. + change, 160. + step as f32 + change);
                now += 16.;
                let (frame, _) = web.frame_passes(now).unwrap();
                assert!(frame.full && frame.composited);
                for layer in &frame.layers {
                    if let Some(last) = layer.tiles.iter().map(|&(_, y)| y).max() {
                        previous = last;
                        farthest = farthest.max(last);
                    }
                }
            }
        }
        assert!(farthest > 10, "never reached distant tiles");
        assert!(previous < 5, "did not return to the first rows");
    }
    craft_ui::debug::set_clips_cut(false);
    craft_ui::debug::set_compositing(false);
}

#[test]
fn sidebar_clamps_to_the_viewport_without_losing_an_explicit_width() {
    use craft_ui::a11y::Role;
    use craft_ui::rx::components::{Sidebar, SidebarItem};
    for resizable in [false, true] {
        let mut web = WebApp::rx(220., 360., move |_| {
            let nav = Sidebar::new()
                .label(Text::untranslated("Mail"))
                .child(SidebarItem::new(Text::untranslated("Inbox")));
            let nav = if resizable {
                nav.resizable(292.)
            } else {
                nav.w(px(380.))
            };
            row().size_full().child(nav).child(column().flex_1()).into()
        });
        web.check_frames();
        let nav = Role::Navigation.labeled("Mail");
        web.frame(0.);
        assert_eq!(web.harness().bounds(nav).width, 220.);
        let preferred = if resizable { 292.0_f32 } else { 380.0_f32 };
        for (step, width) in [500., 340., 212., 600., 601., 220.].into_iter().enumerate() {
            web.resize(width, 360.);
            assert!(web.frame((step + 1) as f64 * 16.).is_some());
            assert_eq!(web.harness().bounds(nav).width, preferred.min(width));
            assert!(web.harness().exists(Role::Button.labeled("Inbox")));
        }
    }
}
