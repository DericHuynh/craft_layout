//! Every gallery page at a phone's width, saved as PNGs.
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, save_png};
use craft_ui_gallery::Page;
fn main() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let size: Vec<f32> = std::env::var("SIZE").ok().map(|v| v.split('x').map(|n| n.parse().unwrap()).collect()).unwrap_or_else(|| vec![448.0, 843.0, 2.25]);
    let (w, h, scale) = (size[0], size[1], size[2]);
    let out = std::path::PathBuf::from(std::env::var("OUT").unwrap());
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    app.frame(0.0);
    for page in Page::ALL {
        app.harness().click(page);
        app.harness().advance(900.0);
        let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
        let rgba = gpu.capture(&mut app, dw, dh, scale);
        save_png(&out.join(format!("{page:?}.png")), dw, dh, &rgba).unwrap();
    }
    let overlaps = app.harness().text_inks();
    println!("{} texts drawn on the last page", overlaps.len());
}
