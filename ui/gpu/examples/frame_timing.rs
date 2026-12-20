//! Where a frame's time goes, at the gallery artifact's phone size: the
//! engine's CPU work (`frame_passes`: reactive updates, layout, paint, damage
//! diff), the renderer's CPU work (encode and submit) and the GPU's (until
//! the queue is idle), for a scroll and a dialog's open animation.
//!
//! `cargo run --release --example frame_timing`

use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;
use std::time::Instant;

fn main() {
    let Some(mut gpu) = Gpu::headless() else { return eprintln!("no GPU adapter") };
    let size: Vec<f32> = std::env::var("SIZE").ok().map(|v| v.split('x').map(|n| n.parse().unwrap()).collect()).unwrap_or_else(|| vec![980.0, 1894.0, 2.25]);
    let (w, h, scale) = (size[0], size[1], size[2]);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let target = Target::new(&gpu.device, dw, dh);
    for scenario in ["scroll controls", "open dialog", "scroll controls (composited)", "open dialog (composited)"] {
        let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
        app.set_pixel_scale(scale);
        craft_ui::debug::set_compositing(scenario.contains("composited"));
        let mut now = 0.0;
        gpu.draw_frame(&mut app, now, &target, scale);
        let page = if scenario.contains("dashboard") { Page::Dashboard } else { Page::Controls };
        app.harness().click(page);
        for _ in 0..60 { now += 16.0; gpu.draw_frame(&mut app, now, &target, scale); }
        if scenario.starts_with("open dialog") {
            // Bring the button into view, then click it.
            while app.harness().bounds("Edit profile").y > h - 100.0 { app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 200.0); now += 16.0; gpu.draw_frame(&mut app, now, &target, scale); }
            app.harness().click("Edit profile");
        }
        let (mut cpu, mut enc, mut gpu_ms, mut n, mut dmg, mut frag, mut tiles, mut comp) = (0.0, 0.0, 0.0, 0, 0.0, 0.0, 0u32, 0.0);
        for _ in 0..40 {
            if scenario.starts_with("scroll") { app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 24.0); }
            now += 16.0;
            let t0 = Instant::now();
            let Some((frame, background)) = app.frame_passes(now) else { continue };
            let t1 = Instant::now();
            gpu.draw_passes(&mut app, &frame, background, &target, scale);
            let t2 = Instant::now();
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let t3 = Instant::now();
            cpu += (t1 - t0).as_secs_f64() * 1e3;
            enc += (t2 - t1).as_secs_f64() * 1e3;
            gpu_ms += (t3 - t2).as_secs_f64() * 1e3;
            let s = gpu.stats();
            dmg += s.damage_pixels as f64 / 1e6;
            frag += s.fragments as f64 / 1e6;
            if std::env::var_os("KINDS").is_some() && !scenario.contains("composited") {
                let k = s.fragments_by_kind.map(|v| (v as f64 / 1e6 * 10.0).round() / 10.0);
                println!("  damage {:.2} Mpx ({} rects) | Mpx fill {} gradient {} shadow {} inset {} border {} fillpath {} stroke {} composite {} | instances {}", s.damage_pixels as f64 / 1e6, s.damage, k[0], k[1], k[2], k[3], k[4], k[5], k[6], k[7], s.instances);
            }
            let c = gpu.composite_stats();
            tiles += c.tiles_rastered;
            comp += c.composited_pixels as f64 / 1e6;
            n += 1;
        }
        let n_f = f64::from(n.max(1));
        println!("{scenario:30} frames {n:3}  engine {:5.2} ms  encode {:5.2} ms  gpu {:5.2} ms  canvas damage {:5.2} Mpx  fragments {:6.2} Mpx  tiles/frame {:4.1}  composited {:5.2} Mpx  held {}", cpu / n_f, enc / n_f, gpu_ms / n_f, dmg / n_f, frag / n_f, f64::from(tiles) / n_f, comp / n_f, gpu.composite_stats().tiles_held);
    }
}
