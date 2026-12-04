//! Leave a page and come back, composited, against a full repaint.
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;
fn main() {
    let Some(mut gpu) = Gpu::headless() else { return };
    for (w, h, scale) in [(448.0f32, 811.0f32, 2.25f32), (980.0, 1814.0, 2.25)] {
        let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
        let (target, reference) = (Target::new(&gpu.device, dw, dh), Target::new(&gpu.device, dw, dh));
        craft_ui::debug::set_compositing(true);
        let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
        app.set_pixel_scale(scale);
        let mut now = 0.0;
        gpu.draw_frame(&mut app, now, &target, scale);
        for page in [Page::Controls, Page::Lists, Page::Controls, Page::Dashboard, Page::Lists, Page::Dashboard, Page::Overlays, Page::Controls, Page::Overlays, Page::Dashboard] {
            app.harness().click(page);
            for _ in 0..20 { now += 16.0; gpu.draw_frame(&mut app, now, &target, scale); }
            // Scroll the page down a way, and the page strip sideways, by touch.
            let (x, y) = (w * 0.6, h * 0.7);
            app.touch(1, x, y, now);
            for k in 1..=8 { now += 16.0; app.touch(0, x, y - 40.0 * k as f32, now); gpu.draw_frame(&mut app, now, &target, scale); }
            app.touch(2, x, y - 320.0, now);
            if w < 700.0 {
                let strip = app.harness().bounds(Page::Tasks);
                let (sx, sy) = (strip.x + 10.0, strip.y + strip.height / 2.0);
                app.touch(1, sx, sy, now);
                for k in 1..=6 { now += 16.0; app.touch(0, sx - 30.0 * k as f32, sy, now); gpu.draw_frame(&mut app, now, &target, scale); }
                app.touch(2, sx - 180.0, sy, now);
            }
            for _ in 0..60 { now += 16.0; gpu.draw_frame(&mut app, now, &target, scale); }
            gpu.draw(&mut app, &reference, scale);
            let (a, b) = (gpu.read(&target), gpu.read(&reference));
            let diff: Vec<usize> = a.chunks(4).zip(b.chunks(4)).enumerate().filter(|(_, (p, q))| p != q).map(|(i, _)| i).collect();
            let span = diff.first().map(|&i| ((i % dw as usize, i / dw as usize), (diff.last().unwrap() % dw as usize, diff.last().unwrap() / dw as usize)));
            println!("{w}x{h} {page:?}: {} px differ {span:?}", diff.len());
        }
    }
}
