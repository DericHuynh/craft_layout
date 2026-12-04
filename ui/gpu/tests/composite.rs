//! Composited frames (scroll containers as tiled layers, `craft_ui`'s
//! compositor) leave exactly the pixels of a flat full repaint, frame by
//! frame while scrolling; and scrolling a composited container repaints
//! nothing of the canvas.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target, save_png};
use craft_ui_gallery::Page;

fn differing(a: &[u8], b: &[u8], width: u32) -> Option<(u32, u32, [u8; 4], [u8; 4])> {
    a.chunks(4).zip(b.chunks(4)).enumerate().find(|(_, (p, q))| p != q).map(|(i, (p, q))| ((i as u32) % width, (i as u32) / width, [p[0], p[1], p[2], p[3]], [q[0], q[1], q[2], q[3]]))
}

#[test]
fn composited_scrolling_matches_a_full_repaint() {
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    for (w, h, scale) in [(980.0f32, 1894.0f32, 2.25f32), (1280.0, 820.0, 1.0), (700.0, 900.0, 1.5)] {
        let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
        let frames = Target::new(&gpu.device, dw, dh);
        let reference = Target::new(&gpu.device, dw, dh);
        let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
        app.set_pixel_scale(scale);
        craft_ui::debug::set_compositing(std::env::var_os("FLAT").is_none());
        let mut now = 0.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
        app.harness().click(Page::Controls);
        for _ in 0..60 {
            now += 16.0;
            gpu.draw_frame(&mut app, now, &frames, scale);
        }
        let mut layered = false;
        let steps = [24.0, 24.0, 300.0, 7.5, 1.0, 900.0, -50.0, -333.0, 2000.0, -24.0, -5000.0, 120.0];
        for (i, dy) in steps.iter().enumerate() {
            app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), *dy);
            now += 16.0;
            if let Some((frame, background)) = app.frame_passes(now) {
                layered |= !frame.layers.is_empty();
                gpu.draw_passes(&mut app, &frame, background, &frames, scale);
            }
            gpu.draw(&mut app, &reference, scale);
            let (a, b) = (gpu.read(&frames), gpu.read(&reference));
            if let Some((x, y, p, q)) = differing(&a, &b, dw) {
                let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
                save_png(&dir.join("composited.png"), dw, dh, &a).unwrap();
                save_png(&dir.join("reference.png"), dw, dh, &b).unwrap();
                panic!("{w}x{h}@{scale}, step {i} (scroll {dy}): pixel ({x}, {y}) composited {p:?}, full repaint {q:?}; images in {}", dir.display());
            }
        }
        assert!(layered || std::env::var_os("FLAT").is_some(), "{w}x{h}@{scale}: the page's scroll container composites");
        craft_ui::debug::set_compositing(false);
    }
}

/// A pure scroll of a composited container repaints nothing of the canvas:
/// the layer moves, and only tiles coming into view raster.
#[test]
fn scrolling_a_layer_repaints_no_canvas() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (980.0f32, 1894.0f32, 2.25f32);
    let target = Target::new(&gpu.device, (w * scale) as u32, (h * scale) as u32);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    craft_ui::debug::set_compositing(true);
    let mut now = 0.0;
    gpu.draw_frame(&mut app, now, &target, scale);
    app.harness().click(Page::Controls);
    for _ in 0..60 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &target, scale);
    }
    let (mut tiles, mut frames) = (0, 0);
    for _ in 0..10 {
        app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 24.0);
        now += 16.0;
        let Some((frame, background)) = app.frame_passes(now) else { continue };
        assert!(frame.damage.is_empty(), "a scroll repaints no canvas: {:?}", frame.damage);
        gpu.draw_passes(&mut app, &frame, background, &target, scale);
        tiles += gpu.composite_stats().tiles_rastered;
        frames += 1;
    }
    assert!(frames > 0);
    eprintln!("{frames} scroll frames rastered {tiles} tiles");
    craft_ui::debug::set_compositing(false);
}

/// A dialog fading and sliding in composites its backdrop and panel as
/// effect layers: the page under them is not repainted while they move, and
/// once they settle the frame is exactly the flat one again.
#[test]
fn a_fading_dialog_composites_and_settles_exact() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (980.0f32, 1894.0f32, 2.25f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let frames = Target::new(&gpu.device, dw, dh);
    let reference = Target::new(&gpu.device, dw, dh);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    craft_ui::debug::set_compositing(true);
    let mut now = 0.0;
    gpu.draw_frame(&mut app, now, &frames, scale);
    app.harness().click(Page::Controls);
    for _ in 0..60 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    while app.harness().bounds("Edit profile").y > h - 100.0 {
        app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 200.0);
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    app.harness().click("Edit profile");
    let (mut effect_frames, mut repainted) = (0, 0u64);
    for _ in 0..40 {
        now += 16.0;
        let Some((frame, background)) = app.frame_passes(now) else { continue };
        let effects = frame.layers.iter().filter(|l| l.clear.a == 0.0).count();
        gpu.draw_passes(&mut app, &frame, background, &frames, scale);
        // From the first frame on, the page under the dialog is not
        // repainted: the dialog mounts into its layers (only the button it
        // opened from repaints, pressed and focused).
        repainted += frame.damage.iter().map(|r| ((r.x1 - r.x0) * (r.y1 - r.y0)) as u64).sum::<u64>();
        if effects > 0 {
            effect_frames += 1;
            if effect_frames == 5 && std::env::var_os("SAVE_FADE").is_some() {
                gpu.draw(&mut app, &reference, scale);
                let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
                save_png(&dir.join("fade.png"), dw, dh, &gpu.read(&frames)).unwrap();
                save_png(&dir.join("fade-reference.png"), dw, dh, &gpu.read(&reference)).unwrap();
            }
        }
    }
    assert!(effect_frames >= 3, "the fade composites: {effect_frames} frames with effect layers");
    let canvas = u64::from(dw) * u64::from(dh);
    assert!(repainted < canvas / 50, "the page under a fading dialog is not repainted: {repainted} px over its entrance");
    // Settled: no effect layer, and exactly the flat frame.
    for _ in 0..10 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    gpu.draw(&mut app, &reference, scale);
    let (a, b) = (gpu.read(&frames), gpu.read(&reference));
    if let Some((x, y, p, q)) = differing(&a, &b, dw) {
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
        save_png(&dir.join("settled.png"), dw, dh, &a).unwrap();
        save_png(&dir.join("settled-reference.png"), dw, dh, &b).unwrap();
        panic!("settled dialog: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
    }
    // Closing it: the page's scroll layer slept under the settled dialog
    // and wakes with its tiles; the settled frame is exact again.
    app.harness().press(craft_ui::prelude::Key::Escape);
    let (mut tiles, mut repainted) = (0, 0u64);
    for _ in 0..40 {
        now += 16.0;
        if let Some((frame, background)) = app.frame_passes(now) {
            repainted += frame.damage.iter().map(|r| ((r.x1 - r.x0) * (r.y1 - r.y0)) as u64).sum::<u64>();
            gpu.draw_passes(&mut app, &frame, background, &frames, scale);
            tiles += gpu.composite_stats().tiles_rastered;
        }
    }
    // Its layers go: where they showed recomposites, and nothing repaints.
    assert!(repainted < canvas / 50, "closing the dialog repaints the page: {repainted} px");
    gpu.draw(&mut app, &reference, scale);
    let (a, b) = (gpu.read(&frames), gpu.read(&reference));
    if let Some((x, y, p, q)) = differing(&a, &b, dw) {
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
        save_png(&dir.join("closed.png"), dw, dh, &a).unwrap();
        save_png(&dir.join("closed-reference.png"), dw, dh, &b).unwrap();
        panic!("closed dialog: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
    }
    assert!(tiles < 80, "closing re-rasters only what changed, not the page's layer: {tiles} tiles");
    eprintln!("{effect_frames} composited fade frames");
    craft_ui::debug::set_compositing(false);
}

/// A scroll layer that sleeps under an overlay keeps its tiles, and
/// changes inside it while it sleeps reach them: after the overlay goes,
/// the frame equals a full repaint.
#[test]
fn a_sleeping_scroll_layer_keeps_up_with_changes() {
    use craft_ui::prelude::*;
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (420.0f32, 700.0f32, 2.0f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let frames = craft_ui_gpu::Target::new(&gpu.device, dw, dh);
    let reference = craft_ui_gpu::Target::new(&gpu.device, dw, dh);
    craft_ui::debug::set_compositing(true);
    let count = HostCell::new(0i32);
    let shown = HostCell::new(false);
    let (n, open) = (count.clone(), shown.clone());
    let mut app = WebApp::rx(w, h, move |_| {
        column().size_full()
            .child(column().size_full().overflow_y_scroll().bg(rgb(0xf5f5f5))
                .child(column().p_4().gap_2().children((0..60).map(move |i| {
                    let row = row().h(px(40.0)).px_3().items_center().bg(rgb(0xffffff));
                    let n = n.clone();
                    if i % 7 == 3 { row.child(text(move |cx| Text::data(format!("Count {}", n.get(cx) * (i + 1))))) } else { row.child(label(craft_ui::rx::Text::data(&format!("Row {i}")))) }
                }))))
            // A translucent group: it cannot be an overlap layer (that needs
            // opacity 1), so the page's layer sleeps while it shows.
            .child(column().bg(rgb(0x000000).with_alpha(128.0 / 255.0)).opacity(0.9).style_with(move |cx, s| if open.get(cx) { s } else { s.hidden() }).place(At::overlay(|at| at.inset_0())))
            .into()
    });
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    // The layers of the last frame painted.
    let mut step = |app: &mut WebApp, gpu: &mut Gpu, n: usize| {
        let mut layers = None;
        for _ in 0..n {
            now += 16.0;
            if let Some((frame, background)) = app.frame_passes(now) {
                layers = Some(frame.layers.len());
                gpu.draw_passes(app, &frame, background, &frames, scale);
            }
        }
        layers
    };
    step(&mut app, &mut gpu, 3);
    app.harness().scroll(craft_ui::app::Target::Point(w / 2.0, h / 2.0), 300.0);
    step(&mut app, &mut gpu, 3);
    shown.set(true);
    assert_eq!(step(&mut app, &mut gpu, 3), Some(0), "the page's layer sleeps under the translucent overlay");
    // Asleep: change rows inside it, in view and out of it.
    for k in 1..4 {
        count.set(k);
        step(&mut app, &mut gpu, 2);
    }
    shown.set(false);
    step(&mut app, &mut gpu, 3);
    // Scroll to where rows changed out of view too.
    for _ in 0..4 {
        app.harness().scroll(craft_ui::app::Target::Point(w / 2.0, h / 2.0), 400.0);
        step(&mut app, &mut gpu, 2);
        gpu.draw(&mut app, &reference, scale);
        let (a, b) = (gpu.read(&frames), gpu.read(&reference));
        if let Some((x, y, p, q)) = differing(&a, &b, dw) {
            let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
            save_png(&dir.join("woken.png"), dw, dh, &a).unwrap();
            save_png(&dir.join("woken-reference.png"), dw, dh, &b).unwrap();
            panic!("after waking: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
        }
    }
    craft_ui::debug::set_compositing(false);
}

/// Switching the theme repaints the composited page exactly in that frame:
/// the scroll layers' backdrops follow the new colors (the tab strip and the
/// page are scroll layers), with no further frame needed.
#[test]
fn a_theme_switch_recolors_scroll_layers_at_once() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (400.0f32, 870.0f32, 2.25f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let (frames, reference) = (Target::new(&gpu.device, dw, dh), Target::new(&gpu.device, dw, dh));
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    app.harness().click(Page::Controls);
    for _ in 0..30 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    for flip in 0..2 {
        app.harness().click("#Ids::Theme");
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
        gpu.draw(&mut app, &reference, scale);
        if let Some((x, y, p, q)) = differing(&gpu.read(&frames), &gpu.read(&reference), dw) {
            panic!("theme switch {flip}: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
        }
    }
    craft_ui::debug::set_compositing(false);
}

/// A sheet sliding in from its edge moves by a translation, so it
/// composites as an effect layer like the dialog: the page under it is not
/// repainted while it slides, and the settled frame is exactly the flat one.
#[test]
fn a_sliding_sheet_composites_and_settles_exact() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (980.0f32, 1894.0f32, 2.25f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let frames = Target::new(&gpu.device, dw, dh);
    let reference = Target::new(&gpu.device, dw, dh);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    craft_ui::debug::set_compositing(true);
    let mut now = 0.0;
    gpu.draw_frame(&mut app, now, &frames, scale);
    app.harness().click(Page::Controls);
    for _ in 0..60 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    while app.harness().bounds("Filters").y > h - 100.0 {
        app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 200.0);
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    app.harness().click("Filters");
    let (mut effect_frames, mut repainted) = (0, 0u64);
    for _ in 0..40 {
        now += 16.0;
        let Some((frame, background)) = app.frame_passes(now) else { continue };
        if frame.layers.iter().any(|l| l.clear.a == 0.0) {
            effect_frames += 1;
        }
        repainted += frame.damage.iter().map(|r| ((r.x1 - r.x0) * (r.y1 - r.y0)) as u64).sum::<u64>();
        gpu.draw_passes(&mut app, &frame, background, &frames, scale);
    }
    assert!(effect_frames >= 3, "the slide composites: {effect_frames} frames with effect layers");
    let canvas = u64::from(dw) * u64::from(dh);
    assert!(repainted < canvas / 50, "the page under a sliding sheet is not repainted: {repainted} px over its entrance");
    for _ in 0..10 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    gpu.draw(&mut app, &reference, scale);
    let (a, b) = (gpu.read(&frames), gpu.read(&reference));
    if let Some((x, y, p, q)) = differing(&a, &b, dw) {
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
        save_png(&dir.join("sheet.png"), dw, dh, &a).unwrap();
        save_png(&dir.join("sheet-reference.png"), dw, dh, &b).unwrap();
        panic!("settled sheet: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
    }
    // And back out: the page is not repainted, and the frame is exact.
    app.harness().press(craft_ui::prelude::Key::Escape);
    let mut repainted = 0u64;
    for _ in 0..40 {
        now += 16.0;
        if let Some((frame, background)) = app.frame_passes(now) {
            repainted += frame.damage.iter().map(|r| ((r.x1 - r.x0) * (r.y1 - r.y0)) as u64).sum::<u64>();
            gpu.draw_passes(&mut app, &frame, background, &frames, scale);
        }
    }
    assert!(repainted < canvas / 50, "closing the sheet repaints the page: {repainted} px");
    gpu.draw(&mut app, &reference, scale);
    let (a, b) = (gpu.read(&frames), gpu.read(&reference));
    if let Some((x, y, p, q)) = differing(&a, &b, dw) {
        panic!("closed sheet: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
    }
    eprintln!("{effect_frames} composited slide frames, {repainted} px repainted closing");
    craft_ui::debug::set_compositing(false);
}

/// An element painted over a scroll container's scrollport (a floating
/// button) composites as an overlap layer of its own, so the container
/// still composites: scrolling repaints none of the canvas, and every frame
/// is the flat frame's pixels.
#[test]
fn a_button_over_a_scrolling_list_gets_a_layer_of_its_own() {
    use craft_ui::prelude::*;
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (420.0f32, 700.0f32, 2.0f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let frames = craft_ui_gpu::Target::new(&gpu.device, dw, dh);
    let reference = craft_ui_gpu::Target::new(&gpu.device, dw, dh);
    craft_ui::debug::set_compositing(true);
    let count = HostCell::new(0i32);
    let n = count.clone();
    let mut app = WebApp::rx(w, h, move |_| {
        column().size_full()
            .child(column().size_full().overflow_y_scroll().bg(rgb(0xf5f5f5))
                .child(column().p_4().gap_2().children((0..60).map(|i| row().h(px(40.0)).px_3().items_center().bg(rgb(0xffffff)).child(label(craft_ui::rx::Text::data(&format!("Row {i}"))))))))
            .child(row().px_4().h(px(48.0)).items_center().rounded_full().bg(rgb(0x2255cc)).text_color(rgb(0xffffff)).child(text(move |cx| Text::data(format!("New item {}", n.get(cx))))).place(At::overlay(|at| at.right(px(16.0)).bottom(px(16.0)))))
            .into()
    });
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    for _ in 0..3 {
        now += 16.0;
        if let Some((frame, background)) = app.frame_passes(now) {
            gpu.draw_passes(&mut app, &frame, background, &frames, scale);
        }
    }
    let mut canvas = 0.0;
    for (i, dy) in [24.0, 300.0, 7.5, 900.0, -50.0, -333.0, 120.0].iter().enumerate() {
        app.harness().scroll(craft_ui::app::Target::Point(w / 2.0, h / 2.0), *dy);
        // The button's own content changes in its layer on some steps.
        if i % 3 == 1 {
            count.set(i as i32);
        }
        now += 16.0;
        if let Some((frame, background)) = app.frame_passes(now) {
            assert!(frame.layers.len() >= 2, "step {i}: the list and the button composite ({} layers)", frame.layers.len());
            canvas += frame.damage.iter().map(|r| f64::from((r.x1 - r.x0) * (r.y1 - r.y0))).sum::<f64>();
            if std::env::var_os("DEBUG_OVERLAP").is_some() { eprintln!("step {i}: damage {:?} composite {:?} layers {:?}", frame.damage, frame.composite, frame.layers.iter().map(|l| (l.id, l.tiles.len(), &l.damage, l.composite.rim(), match &l.composite { craft_ui::render::Composite::Split { interior, .. } => interior.clone(), _ => vec![] })).collect::<Vec<_>>()); }
            gpu.draw_passes(&mut app, &frame, background, &frames, scale);
        }
        gpu.draw(&mut app, &reference, scale);
        let (a, b) = (gpu.read(&frames), gpu.read(&reference));
        if let Some((x, y, p, q)) = differing(&a, &b, dw) {
            let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
            save_png(&dir.join("overlap.png"), dw, dh, &a).unwrap();
            save_png(&dir.join("overlap-reference.png"), dw, dh, &b).unwrap();
            panic!("step {i} (scroll {dy}): pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
        }
    }
    assert_eq!(canvas, 0.0, "scrolling under the button repaints no canvas");
    craft_ui::debug::set_compositing(false);
}

/// A card zooming in (its scale animating to 1) composites as an effect
/// layer drawn scaled: no frame of the zoom repaints the canvas, each is
/// close to the flat frame (the layer is filtered, as Chromium composites
/// a scale animation), and once it settles the frame is the flat frame's
/// pixels exactly.
#[test]
fn a_zooming_card_composites_scaled_and_settles_exact() {
    use craft_ui::prelude::*;
    transformed_card_settles_exact("zoom", 0.9, &[0.92, 0.94, 0.96, 0.98, 0.99], 1.0, |s, v| s.visual_scale(v));
}

/// The same for a card turning back to upright: drawn rotated while it
/// turns, exact once it settles.
#[test]
fn a_turning_card_composites_rotated_and_settles_exact() {
    use craft_ui::prelude::*;
    transformed_card_settles_exact("turn", 12.0, &[10.0, 7.0, 4.0, 2.0, 1.0], 0.0, |s, v| s.visual_rotate(v));
}

/// A card whose transform goes from `start` through `steps` to `rest`, set
/// by `apply`: while it moves it composites through a layer transform and
/// repaints no canvas, each frame near the flat frame; at rest, exact.
fn transformed_card_settles_exact(what: &str, start: f32, steps: &[f32], rest: f32, apply: fn(craft_ui::style::StyleRefinement, f32) -> craft_ui::style::StyleRefinement) {
    use craft_ui::prelude::*;
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (420.0f32, 700.0f32, 2.0f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let frames = craft_ui_gpu::Target::new(&gpu.device, dw, dh);
    let reference = craft_ui_gpu::Target::new(&gpu.device, dw, dh);
    craft_ui::debug::set_compositing(true);
    let value = HostCell::new(start);
    let v = value.clone();
    let _ = rest;
    let mut app = WebApp::rx(w, h, move |_| {
        column().size_full().bg(rgb(0xf0f0f0)).p_4().gap_2()
            .children((0..6).map(|i| row().h(px(40.0)).px_3().items_center().bg(rgb(0xffffff)).child(label(craft_ui::rx::Text::data(&format!("Row {i}"))))))
            .child(column().w(px(240.0)).p_4().gap_2().rounded_lg().bg(rgb(0xffffff)).border_1().border_color(Sides::ALL, rgb(0x3355aa))
                .child(craft_ui::rx::Text::fixed("Moving card")).child(craft_ui::rx::Text::fixed("Second line of text"))
                .style_with(move |cx, s| apply(s, v.get(cx))).place(At::overlay(|at| at.left(px(80.0)).top(px(300.0)))))
            .into()
    });
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    let mut frame = |app: &mut WebApp, gpu: &mut Gpu| {
        now += 16.0;
        app.frame_passes(now).map(|(frame, background)| {
            let canvas: i64 = frame.damage.iter().map(|r| i64::from((r.x1 - r.x0) * (r.y1 - r.y0))).sum();
            let moved = frame.layers.iter().any(|l| matches!(l.composite, craft_ui::render::Composite::Blend { transform: Some(_), .. }));
            gpu.draw_passes(app, &frame, background, &frames, scale);
            (canvas, moved)
        })
    };
    for _ in 0..3 {
        frame(&mut app, &mut gpu);
    }
    let card = (240.0 * scale * 130.0 * scale) as i64;
    for (k, step) in steps.iter().enumerate() {
        value.set(*step);
        let (canvas, moved) = frame(&mut app, &mut gpu).expect("a frame for the motion");
        if k > 0 {
            assert!(moved, "{what} {step}: the card composites through its transform");
            assert_eq!(canvas, 0, "{what} {step}: no canvas repaints while it moves");
        }
        gpu.draw(&mut app, &reference, scale);
        let (a, b) = (gpu.read(&frames), gpu.read(&reference));
        let far = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 96)).count() as i64;
        if std::env::var_os("DEBUG_MOTION").is_some() {
            let near = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
            eprintln!("{what} {step}: canvas {canvas} moved {moved} differing {near} far {far} card {card}");
        }
        if far * 20 >= card {
            let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
            save_png(&dir.join(format!("{what}.png")), dw, dh, &a).unwrap();
            save_png(&dir.join(format!("{what}-reference.png")), dw, dh, &b).unwrap();
            panic!("{what} {step}: {far} pixels far from the flat frame; images in {}", dir.display());
        }
    }
    value.set(rest);
    for _ in 0..8 {
        frame(&mut app, &mut gpu);
    }
    gpu.draw(&mut app, &reference, scale);
    let (a, b) = (gpu.read(&frames), gpu.read(&reference));
    if let Some((x, y, p, q)) = differing(&a, &b, dw) {
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
        save_png(&dir.join(format!("{what}-settled.png")), dw, dh, &a).unwrap();
        save_png(&dir.join(format!("{what}-settled-reference.png")), dw, dh, &b).unwrap();
        panic!("{what} settled: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}");
    }
    craft_ui::debug::set_compositing(false);
}

/// At a phone's size: the delete dialog closing as a toast comes in, then
/// the newest of two toasts dismissed while the older slides down. Every
/// frame composited equals a full repaint (no ghost of a toast, no flash).
#[test]
fn overlays_going_at_a_phone_size_leave_exact_frames() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (400.0f32, 860.0f32, 2.0f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let frames = Target::new(&gpu.device, dw, dh);
    let reference = Target::new(&gpu.device, dw, dh);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    craft_ui::debug::set_compositing(true);
    let mut now = 0.0;
    gpu.draw_frame(&mut app, now, &frames, scale);
    app.harness().click(Page::Controls);
    for _ in 0..30 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
    }
    let at = app.harness().bounds("#Ids::OpenDelete").y;
    app.harness().scroll(craft_ui::app::Target::Point(w * 0.5, h * 0.5), at - 300.0);
    let mut step = |app: &mut WebApp, gpu: &mut Gpu, now: &mut f64, what: &str, n: usize| {
        for i in 0..n {
            *now += 16.0;
            if let Some((frame, background)) = app.frame_passes(*now) {
                gpu.draw_passes(app, &frame, background, &frames, scale);
            }
            gpu.draw(app, &reference, scale);
            let (a, b) = (gpu.read(&frames), gpu.read(&reference));
            // A fade blends its layer once, the flat frame each member:
            // a level or two apart is rounding, more is a wrong pixel.
            let off = a.chunks(4).zip(b.chunks(4)).enumerate().find(|(_, (p, q))| p.iter().zip(q.iter()).any(|(u, v)| u.abs_diff(*v) > 6));
            if let Some((at, (p, q))) = off {
                let (x, y) = (at as u32 % dw, at as u32 / dw);
                let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
                save_png(&dir.join("phone.png"), dw, dh, &a).unwrap();
                save_png(&dir.join("phone-reference.png"), dw, dh, &b).unwrap();
                panic!("{what}, frame {i}: pixel ({x}, {y}) composited {p:?}, full repaint {q:?}; images in {}", dir.display());
            }
        }
    };
    step(&mut app, &mut gpu, &mut now, "scrolled", 10);
    app.harness().click("#Ids::OpenDelete");
    step(&mut app, &mut gpu, &mut now, "dialog opening", 30);
    app.harness().click("Delete");
    step(&mut app, &mut gpu, &mut now, "dialog closing", 40);
    app.harness().click("#Ids::Notify");
    step(&mut app, &mut gpu, &mut now, "first toast", 10);
    app.harness().click("#Ids::Notify");
    step(&mut app, &mut gpu, &mut now, "second toast", 30);
    let mut closes: Vec<_> = app.harness().text_inks().into_iter().filter(|(t, _)| t == "Close").map(|(_, b)| b).collect();
    closes.sort_by(|a, b| a.y.total_cmp(&b.y));
    let newest = *closes.last().unwrap();
    app.harness().click(craft_ui::app::Target::Point(newest.x + newest.width / 2.0, newest.y + newest.height / 2.0));
    step(&mut app, &mut gpu, &mut now, "newest toast dismissed", 40);
    craft_ui::debug::set_compositing(false);
}
