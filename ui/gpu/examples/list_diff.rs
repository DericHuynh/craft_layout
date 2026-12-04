//! The ticket list scrolled, composited, against a full repaint: where
//! they differ, and pictures of both.
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target, save_png};
use craft_ui_gallery::Page;
fn main() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let size: Vec<f32> = std::env::var("SIZE").ok().map(|v| v.split('x').map(|n| n.parse().unwrap()).collect()).unwrap_or_else(|| vec![448.0, 843.0, 2.25]);
    let (w, h, scale) = (size[0], size[1], size[2]);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let frames = Target::new(&gpu.device, dw, dh);
    let reference = Target::new(&gpu.device, dw, dh);
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    gpu.draw_frame(&mut app, now, &frames, scale);
    app.harness().click(Page::Lists);
    for _ in 0..40 { now += 16.0; gpu.draw_frame(&mut app, now, &frames, scale); }
    for step in 0..12 {
        app.harness().scroll("#Ids::Tickets", 37.0);
        now += 16.0;
        let mut layers = String::new();
        if let Some((frame, bg)) = app.frame_passes(now) {
            layers = frame.layers.iter().map(|l| format!("{} clip {:?} clear {:?}; ", l.id, l.clip, l.clear)).collect();
            gpu.draw_passes(&mut app, &frame, bg, &frames, scale);
        }
        gpu.draw(&mut app, &reference, scale);
        let (a, b) = (gpu.read(&frames), gpu.read(&reference));
        let diff: Vec<(u32, u32)> = a.chunks(4).zip(b.chunks(4)).enumerate().filter(|(_, (p, q))| p != q).map(|(i, _)| ((i as u32) % dw, (i as u32) / dw)).collect();
        if !diff.is_empty() {
            let (x0, y0) = (diff.iter().map(|d| d.0).min().unwrap(), diff.iter().map(|d| d.1).min().unwrap());
            let (x1, y1) = (diff.iter().map(|d| d.0).max().unwrap(), diff.iter().map(|d| d.1).max().unwrap());
            println!("step {step}: {} pixels differ in x {x0}..{x1} y {y0}..{y1}; layers {layers}", diff.len());
            let dir = std::env::temp_dir();
            save_png(&dir.join("list-composited.png"), dw, dh, &a).unwrap();
            save_png(&dir.join("list-reference.png"), dw, dh, &b).unwrap();
            println!("saved in {}", dir.display());
            return;
        }
    }
    println!("no difference");
    gpu.draw(&mut app, &reference, scale);
    let b = gpu.read(&reference);
    save_png(&std::env::temp_dir().join("list-mid.png"), dw, dh, &b).unwrap();
    let r = app.harness().bounds("#Ids::Tickets");
    println!("list bounds {r:?}");
}
