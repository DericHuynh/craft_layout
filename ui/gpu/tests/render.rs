//! The gallery drawn on the GPU, against the same frames drawn by the 2D
//! canvas renderer's model: pixels that must match do.

use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, save_png};


#[test]
fn the_gallery_renders_on_the_gpu() {
    let Some(mut gpu) = Gpu::headless() else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let (width, height, scale) = (1280u32, 820u32, 1.0f32);
    let mut app = WebApp::new(width as f32, height as f32, craft_ui_gallery::gallery);
    app.frame(0.0);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let pixel = |rgba: &[u8], x: u32, y: u32| -> [u8; 4] { let at = ((y * width + x) * 4) as usize; [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]] };
    for (nav, name) in [("#nav-dashboard", "dashboard"), ("#nav-tasks", "tasks"), ("#nav-overlays", "overlays")] {
        app.harness().click(nav);
        if name == "overlays" {
            app.harness().click("#menu-trigger");
        }
        app.harness().advance(900.0);
        let rgba = gpu.capture(&mut app, width, height, scale);
        save_png(&dir.join(format!("gpu-{name}.png")), width, height, &rgba).unwrap();
        // The content area's muted ground, as the 2D canvas draws it in
        // Chromium (245, 245, 245).
        assert_eq!(pixel(&rgba, 1270, 810), [245, 245, 245, 255], "{name}: the content's ground");
        // The sidebar is white.
        assert_eq!(pixel(&rgba, 120, 600), [0xff, 0xff, 0xff, 0xff], "{name}: the sidebar");
    }
    eprintln!("frames in {}", dir.display());
}
