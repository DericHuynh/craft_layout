//! Switch the theme, composited, and compare each frame with a full repaint.
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;
fn main() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (400.0f32, 870.0f32, 2.25f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let (target, reference) = (Target::new(&gpu.device, dw, dh), Target::new(&gpu.device, dw, dh));
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    for page in [Page::Controls, Page::Data] {
        app.harness().click(page);
        for _ in 0..30 { now += 16.0; gpu.draw_frame(&mut app, now, &target, scale); }
        for flip in 0..2 {
            app.harness().click("#Ids::BarTheme");
            let mut last = String::new();
            for f in 0..30 {
                now += 16.0;
                let drew = app.frame_passes(now).map(|(frame, bg)| { gpu.draw_passes(&mut app, &frame, bg, &target, scale); });
                gpu.draw(&mut app, &reference, scale);
                let (ta, tb) = (gpu.read(&target), gpu.read(&reference));
                let d: Vec<usize> = ta.chunks(4).zip(tb.chunks(4)).enumerate().filter(|(_, (p, q))| p != q).map(|(i, _)| i).collect();
                let n = d.len();
                if n > 0 && n < 1000 { let (a, b) = (d[0], d[n - 1]); println!("   span ({}, {})-({}, {}) {:?} vs {:?}", a % dw as usize, a / dw as usize, b % dw as usize, b / dw as usize, &ta[a * 4..a * 4 + 4], &tb[a * 4..a * 4 + 4]); }
                let line = format!("{page:?} flip {flip} frame {f}: drew {} differ {n}", drew.is_some());
                if line[line.find("drew").unwrap()..] != last[last.find("drew").unwrap_or(0)..] || f == 29 { println!("{line}"); }
                last = line;
            }
        }
    }
}
