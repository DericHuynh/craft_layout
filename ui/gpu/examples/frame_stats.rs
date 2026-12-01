//! What each frame of an opening and closing dialog sends the GPU, at the
//! gallery artifact's phone size (980 × 1894 at 2.25): render passes, draw
//! calls, instances, bytes uploaded, fragments shaded and attachment pixels
//! loaded and stored.
//!
//! `cargo run --release --example frame_stats [label]`

use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;

fn main() {
    let label = std::env::args().nth(1).unwrap_or_else(|| "Edit profile".into());
    let Some(mut gpu) = Gpu::headless() else { return eprintln!("no GPU adapter") };
    let (w, h, scale) = (980.0f32, 1894.0f32, 2.25f32);
    let (dw, dh) = ((w * scale) as u32, (h * scale) as u32);
    let mut app = WebApp::new(w, h, craft_ui_gallery::gallery);
    app.set_pixel_scale(scale);
    let target = Target::new(&gpu.device, dw, dh);
    let mut now = 0.0;
    gpu.draw_frame(&mut app, now, &target, scale);
    app.harness().click(Page::Controls);
    for _ in 0..80 {
        now += 16.0;
        gpu.draw_frame(&mut app, now, &target, scale);
    }
    let whole = u64::from(dw) * u64::from(dh);
    println!("canvas {dw} x {dh} = {:.1} Mpx", whole as f64 / 1e6);
    println!("{:>5} {:>6} {:>9} {:>7} {:>6} {:>6} {:>9} {:>10} {:>11}", "ms", "damage", "dmg Mpx", "passes", "draws", "inst", "upload", "frag Mpx", "attach Mpx");
    for (step, act) in [("open", None), ("close", Some(()))] {
        match act {
            None => { app.harness().click(label.as_str()); }
            Some(()) => { app.harness().press(craft_ui::prelude::Key::Escape); }
        }
        println!("-- {step}");
        let start = now;
        for _ in 0..30 {
            now += 16.0;
            let Some((frame, background)) = app.frame_passes(now) else { continue };
            gpu.draw_passes(&mut app, &frame, background, &target, scale);
            let s = gpu.stats();
            if std::env::var_os("KINDS").is_some() {
                let k = s.fragments_by_kind.map(|v| (v as f64 / 1e6 * 10.0).round() / 10.0);
                println!("      layer textures {} ({:.2} Mpx)", s.layer_textures, s.layer_texture_pixels as f64 / 1e6);
                println!("      main passes {} | Mpx fill {} gradient {} shadow {} inset {} border {} glyph/fill path {} stroke {} composite {}", s.main_passes, k[0], k[1], k[2], k[3], k[4], k[5], k[6], k[7]);
            }
            if std::env::var_os("DAMAGE").is_some() {
                println!("      damage {:?}", frame.damage.iter().map(|r| (r.x0, r.y0, r.x1, r.y1)).collect::<Vec<_>>());
            }
            println!("{:>5} {:>6} {:>9.2} {:>7} {:>6} {:>6} {:>8}K {:>10.2} {:>11.1}", now - start, s.damage, s.damage_pixels as f64 / 1e6, s.render_passes, s.draw_calls, s.instances, s.upload_bytes / 1024, s.fragments as f64 / 1e6, s.attachment_pixels as f64 / 1e6);
        }
    }
}
