//! First frame of each benchmark scenario against the median of the rest,
//! natively (CPU, frame to GPU idle), flat and composited.
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;
use std::time::Instant;
fn main() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (448.0f32, 811.0f32, 2.25f32);
    let target = Target::new(&gpu.device, (w * scale) as u32, (h * scale) as u32);
    for composited in [true, false] {
        craft_ui::debug::set_compositing(composited);
        let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
        app.set_pixel_scale(scale);
        let mut now = 0.0;
        let mut frame = |app: &mut WebApp, gpu: &mut Gpu, now: f64| {
            let t = Instant::now();
            let drew = gpu.draw_frame(app, now, &target, scale);
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            drew.then(|| t.elapsed().as_secs_f64() * 1e3)
        };
        frame(&mut app, &mut gpu, now);
        let mut run = |app: &mut WebApp, gpu: &mut Gpu, now: &mut f64, name: &str, act: &mut dyn FnMut(&mut WebApp, usize) -> bool| {
            for _ in 0..20 { *now += 16.0; frame(app, gpu, *now); }
            let mut times = Vec::new();
            for i in 0..40 {
                let more = act(app, i);
                *now += 16.0;
                if let Some(ms) = frame(app, gpu, *now) { times.push(ms); }
                if !more && i > 30 { break; }
            }
            let first = times.first().copied().unwrap_or(0.0);
            let mut rest = times[1.min(times.len())..].to_vec();
            rest.sort_by(f64::total_cmp);
            let med = rest.get(rest.len() / 2).copied().unwrap_or(0.0);
            println!("{} {name:12} first {first:6.2} ms  rest median {med:5.2} ms  ({} frames)", if composited { "composited" } else { "flat      " }, times.len());
        };
        app.harness().click(Page::Controls);
        let point = craft_ui::app::Target::Point(w * 0.6, h * 0.5);
        run(&mut app, &mut gpu, &mut now, "page scroll", &mut |app, _| { app.harness().scroll(point.clone(), 24.0); true });
        app.harness().click(Page::Lists);
        run(&mut app, &mut gpu, &mut now, "list scroll", &mut |app, _| { app.harness().scroll("#Ids::Tickets", 24.0); true });
        app.harness().click(Page::Controls);
        run(&mut app, &mut gpu, &mut now, "dialog open", &mut |app, i| { if i == 0 { app.harness().click("Edit profile"); } false });
        run(&mut app, &mut gpu, &mut now, "dialog close", &mut |app, i| { if i == 0 { app.harness().press(craft_ui::prelude::Key::Escape); } false });
    }
}
