//! The phone benchmark's steps, natively and composited, to see a panic.
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;
fn main() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let size: Vec<f32> = std::env::var("SIZE").ok().map(|v| v.split('x').map(|n| n.parse().unwrap()).collect()).unwrap_or_else(|| vec![448.0, 843.0, 2.25]);
    let (w, h, scale) = (size[0], size[1], size[2]);
    let target = Target::new(&gpu.device, (w * scale) as u32, (h * scale) as u32);
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    let mut step = |app: &mut WebApp, gpu: &mut Gpu, n: usize, label: &str| {
        for _ in 0..n {
            now += 16.0;
            eprintln!("STEP {label}");
            gpu.draw_frame(app, now, &target, scale);
        }
    };
    let point = craft_ui::app::Target::Point(w * 0.6, h * 0.5);
    step(&mut app, &mut gpu, 2, "start");
    app.harness().click(Page::Controls);
    step(&mut app, &mut gpu, 50, "controls");
    app.harness().scroll(point.clone(), -100000.0);
    step(&mut app, &mut gpu, 20, "top");
    for _ in 0..90 { app.harness().scroll(point.clone(), 24.0); step(&mut app, &mut gpu, 1, "slow"); }
    app.harness().scroll(point.clone(), -100000.0);
    step(&mut app, &mut gpu, 20, "top");
    for _ in 0..45 { app.harness().scroll(point.clone(), 140.0); step(&mut app, &mut gpu, 1, "fast"); }
    app.harness().scroll(point.clone(), -100000.0);
    step(&mut app, &mut gpu, 20, "top");
    app.harness().click(Page::Lists);
    step(&mut app, &mut gpu, 50, "lists");
    app.harness().scroll("#Ids::Tickets", -100000.0);
    step(&mut app, &mut gpu, 20, "list top");
    for _ in 0..90 { app.harness().scroll("#Ids::Tickets", 24.0); step(&mut app, &mut gpu, 1, "list slow"); }
    for _ in 0..45 { app.harness().scroll("#Ids::Tickets", 140.0); step(&mut app, &mut gpu, 1, "list fast"); }
    app.harness().scroll("#Ids::Tickets", -100000.0);
    step(&mut app, &mut gpu, 20, "list back");
    app.harness().click(Page::Controls);
    step(&mut app, &mut gpu, 50, "controls again");
    println!("finished without a panic");
}
