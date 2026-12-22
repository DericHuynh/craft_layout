//! Pixel moves (`Frame::moves`) on the GPU: frames that copy moved pixels
//! before their passes leave exactly the pixels of a full repaint, frame by
//! frame, while a flat scroll container scrolls (its content moves) and
//! while a gallery page does (its scrollbar, painted over it, keeps it from
//! moving). The engine's side (every
//! moved pixel shows the old frame's stack moved, `proofs/repaint.rs`) is
//! checked in `craft_ui`'s `tests/pixel_moves.rs`; this checks the
//! renderer's premise, that whole-pixel copies equal a repaint.

use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
use craft_ui_gpu::{Gpu, Target, save_png};

fn differing(a: &[u8], b: &[u8], width: u32) -> Option<(u32, u32, [u8; 4], [u8; 4])> {
    a.chunks(4).zip(b.chunks(4)).enumerate().find(|(_, (p, q))| p != q).map(|(i, (p, q))| ((i as u32) % width, (i as u32) / width, [p[0], p[1], p[2], p[3]], [q[0], q[1], q[2], q[3]]))
}

/// A list in a plain scroll container.
fn list<'b>(_: &mut craft_ui::rx::Ui<'b>) -> craft_ui::rx::View<'b> {
    use craft_ui::prelude::*;
    let mut rows = column().w_full().flex_shrink_0().p(px(16.)).gap_2();
    for i in 0..90u32 {
        let ink = rgb([0x334155, 0x276dc0, 0x935100][i as usize % 3]);
        rows = rows.child(row().h(px(60.)).flex_shrink_0().px_4().items_center().rounded_lg().bg(ink).text_color(rgb(0xffffff)).child(Text::data(format!("Row {i}"))));
    }
    column().size_full().overflow_y_scroll().bg(rgb(0x192334)).child(rows).into()
}

#[test]
fn moved_pixels_match_a_full_repaint() {
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    for ((w, h, scale), page) in [(1280.0f32, 820.0f32, 1.0f32), (700.0, 900.0, 2.0), (980.0, 1894.0, 2.25)].into_iter().flat_map(|size| [(size, None), (size, Some(Page::Controls))]) {
        let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
        let frames = Target::new(&gpu.device, dw, dh);
        let reference = Target::new(&gpu.device, dw, dh);
        craft_ui::debug::set_compositing(false);
        craft_ui::debug::set_pixel_moves(true);
        let mut app = if page.is_some() { WebApp::rx(w, h, craft_ui_gallery::app) } else { WebApp::rx(w, h, list) };
        app.set_pixel_scale(scale);
        app.check_frames();
        let mut now = 0.0;
        gpu.draw_frame(&mut app, now, &frames, scale);
        if let Some(page) = page { app.harness().click(page); }
        for _ in 0..60 {
            now += 16.0;
            gpu.draw_frame(&mut app, now, &frames, scale);
        }
        let mut moved = 0;
        let steps = [24.0, 24.0, 300.0, 7.5, 1.0, 900.0, -50.0, -333.0, 2000.0, -24.0, -5000.0, 120.0];
        for (i, dy) in steps.iter().enumerate() {
            app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), *dy);
            now += 16.0;
            if let Some((frame, background)) = app.frame_passes(now) {
                moved += frame.moves.len();
                gpu.draw_passes(&mut app, &frame, background, &frames, scale);
            }
            gpu.draw(&mut app, &reference, scale);
            let (a, b) = (gpu.read(&frames), gpu.read(&reference));
            if let Some((x, y, p, q)) = differing(&a, &b, dw) {
                let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
                save_png(&dir.join("moved.png"), dw, dh, &a).unwrap();
                save_png(&dir.join("reference.png"), dw, dh, &b).unwrap();
                panic!("{page:?} {w}x{h}@{scale}, step {i} (scroll {dy}): pixel ({x}, {y}) moved {p:?}, full repaint {q:?}; images in {}", dir.display());
            }
        }
        assert!(moved > 0 || page.is_some(), "{w}x{h}@{scale}: scrolling moves pixels");
        craft_ui::debug::set_pixel_moves(false);
    }
}

/// Whole-pixel scrolling can move a plain subtree even if another part of
/// the window rotates. A rotation inside the scrollport needs fresh paint.
#[test]
fn only_rotations_in_the_scrolling_content_prevent_copying() {
    use craft_ui::prelude::*;
    for rotate_inside in [false, true] {
        craft_ui::debug::set_compositing(false);
        craft_ui::debug::set_pixel_moves(true);
        let mut app = WebApp::rx(400., 300., move |_| {
            let bar = || column().w(px(40.)).h(px(20.)).bg(rgb(0x6387cd)).visual_rotate(10.);
            let content = column().h(px(900.)).flex_shrink_0().bg(rgb(0x334155));
            let content = if rotate_inside { content.child(bar()) } else { content };
            row().size_full()
                .child(column().w(px(200.)).h_full().overflow_y_scroll().bg(rgb(0x192334)).child(content))
                .child(column().w(px(200.)).h_full().items_center().child(bar()))
                .into()
        });
        app.check_frames();
        app.frame_passes(0.);
        app.harness().scroll(craft_ui::app::Target::Point(50., 80.), 30.);
        let (frame, _) = app.frame_passes(16.).expect("scroll frame");
        craft_ui::debug::set_pixel_moves(false);
        assert_eq!(frame.moves.is_empty(), rotate_inside);
    }
}
