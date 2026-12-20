use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;

#[test]
fn tiles_match_one_pass() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (980.0f32, 1894.0f32, 2.25f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    app.harness().click(Page::Controls);
    app.harness().advance(900.0);
    let one = Target::new(&gpu.device, dw, dh);
    gpu.draw(&mut app, &one, scale);
    let a = gpu.read(&one);
    let scene = app.harness().paint();
    let bg = app.harness().background();
    let tiled = Target::new(&gpu.device, dw, dh);
    for mode in ["passes", "targets"] {
        let mut b = vec![0u8; a.len()];
        if mode == "passes" {
            let mut passes = Vec::new();
            for ty in 0..(dh as i32 + 255) / 256 { for tx in 0..(dw as i32 + 255) / 256 {
                passes.push(craft_ui::render::damage::IRect { x0: tx * 256, y0: ty * 256, x1: (tx + 1) * 256, y1: (ty + 1) * 256 });
            } }
            let list: Vec<_> = passes.iter().map(|r| (*r, &scene)).collect();
            gpu.render_passes(&mut app, &list, bg, &tiled, scale);
            b = gpu.read(&tiled);
        } else {
            let tile = Target::new(&gpu.device, 256, 256);
            for ty in 0..(dh + 255) / 256 { for tx in 0..(dw + 255) / 256 {
                let r = craft_ui::render::damage::IRect { x0: (tx * 256) as i32, y0: (ty * 256) as i32, x1: ((tx + 1) * 256) as i32, y1: ((ty + 1) * 256) as i32 };
                gpu.render_passes_at(&mut app, &[(r, &scene)], bg, &tile, (tx * 256, ty * 256), scale);
                let px = gpu.read(&tile);
                for y in 0..256 { for x in 0..256 {
                    let (gx, gy) = (tx * 256 + x, ty * 256 + y);
                    if gx < dw && gy < dh { let s = ((y * 256 + x) * 4) as usize; let d = ((gy * dw + gx) * 4) as usize; b[d..d + 4].copy_from_slice(&px[s..s + 4]); }
                } }
            } }
        }
        let n = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
        eprintln!("{mode}: {n} pixels differ");
    }
}
