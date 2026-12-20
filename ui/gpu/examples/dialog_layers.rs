//! Tiles rastered and layers per frame while a dialog opens, sits and
//! closes, composited, at the size of a desktop-mode phone browser.
use craft_ui::web::WebApp;
use craft_ui_gpu::{Gpu, Target};
use craft_ui_gallery::Page;

fn main() {
    let Some(mut gpu) = Gpu::headless() else { return };
    let (w, h, scale) = (980.0f32, 1894.0f32, 2.25f32);
    let target = Target::new(&gpu.device, (w * scale) as u32, (h * scale) as u32);
    let reference = Target::new(&gpu.device, (w * scale) as u32, (h * scale) as u32);
    let mut diverged = false;
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    gpu.draw_frame(&mut app, now, &target, scale);
    app.harness().click(Page::Controls);
    for _ in 0..60 { now += 16.0; gpu.draw_frame(&mut app, now, &target, scale); }
    while app.harness().bounds("Edit profile").y > h - 100.0 {
        app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 200.0);
        now += 16.0;
        gpu.draw_frame(&mut app, now, &target, scale);
    }
    for _ in 0..10 { now += 16.0; gpu.draw_frame(&mut app, now, &target, scale); }
    {
        gpu.draw(&mut app, &reference, scale);
        let (a, b) = (gpu.read(&target), gpu.read(&reference));
        println!("before: {} px differ", a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count());
        let dw = (w * scale) as usize;
        let h: u64 = b.chunks(4).enumerate().filter(|(i, _)| { let (x, y) = (i % dw, i / dw); (646..=716).contains(&x) && (16..=54).contains(&y) }).map(|(_, p)| p[0] as u64).sum();
        println!("switch truth before: {h}; thumb bounds {:?}", app.harness().bounds("#Ids::Locked"));
    }
    let report = |app: &mut WebApp| {
        let b = app.harness().bounds(craft_ui::app::Target::IdText("Ids::Locked"));
        let scene = app.harness().paint();
        for op in &scene.ops {
            let s = format!("{op:?}");
            if let craft_ui::render::PaintOp::Quad { bounds, .. } = op {
                if bounds.y < b.bottom() + 4.0 && bounds.bottom() > b.y - 4.0 && bounds.x < b.x + 40.0 && bounds.right() > b.x { println!("  {}", &s[..s.len().min(400)]); }
            }
        }
    };
    report(&mut app);
    for (step, frames) in [("open", 40), ("close", 40)] {
        if step == "open" { app.harness().click("Edit profile"); } else { app.harness().press(craft_ui::prelude::Key::Escape); }
        println!("-- {step}");
        for f in 0..frames {
            now += 16.0;
            let Some((frame, bg)) = app.frame_passes(now) else { continue };
            let layers: Vec<String> = frame.layers.iter().map(|l| format!("{}{}", l.id, if l.clear.a == 0.0 { "e" } else { "s" })).collect();
            let t = std::time::Instant::now();
            gpu.draw_passes(&mut app, &frame, bg, &target, scale);
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let c = gpu.composite_stats();
            print!("{ms:5.2} ms ");
            {
                let b = app.harness().bounds(craft_ui::app::Target::IdText("Ids::Locked"));
                let knob = app.harness().paint().ops.iter().find_map(|op| match op { craft_ui::render::PaintOp::Quad { bounds, .. } if bounds.width == 16.0 && (bounds.y - b.y - 1.78).abs() < 0.5 && bounds.x < b.x + 40.0 => Some(bounds.x), _ => None });
                print!("knob {knob:?} ");
            }
            if !diverged {
                gpu.draw(&mut app, &reference, scale);
                let (a, b) = (gpu.read(&target), gpu.read(&reference));
                let dw = (w * scale) as usize;
                let n = a.chunks(4).zip(b.chunks(4)).enumerate().filter(|(i, (p, q))| { let (x, y) = (i % dw, i / dw); p != q && (646..=716).contains(&x) && (16..=54).contains(&y) }).count();
                let h: u64 = b.chunks(4).enumerate().filter(|(i, _)| { let (x, y) = (i % dw, i / dw); (646..=716).contains(&x) && (16..=54).contains(&y) }).map(|(_, p)| p[0] as u64).sum();
                print!("[switch {n} truth {h}] ");
            }
            for l in &frame.layers { print!("<{} t{} d{:.2} p{} r{} rp{}> ", l.id, l.tiles.len(), l.damage.iter().map(|r| ((r.x1 - r.x0) * (r.y1 - r.y0)) as f64).sum::<f64>() / 1e6, l.passes.len(), l.composite.rim().len(), match &l.composite { craft_ui::render::Composite::Split { rim_passes, .. } => rim_passes.len(), _ => 0 }); }
            println!("{f:3} damage {:6.2} Mpx  tiles {:3}  layers {:?} retired {:?} composite {:?} rim {:?}", frame.damage.iter().map(|r| ((r.x1 - r.x0) * (r.y1 - r.y0)) as f64).sum::<f64>() / 1e6, c.tiles_rastered, layers, frame.retired, frame.composite.len(), frame.layers.iter().map(|l| l.composite.rim().len()).collect::<Vec<_>>());
        }
    }
    println!("after:"); report(&mut app);
}
