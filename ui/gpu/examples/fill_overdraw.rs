//! The largest boxes one scroll frame replays, by device pixels inside the
//! damage: where the shaded fills come from.
use craft_ui::render::PaintOp;
use craft_ui::web::WebApp;
use craft_ui_gallery::Page;

fn main() {
    let (w, h, scale) = (980.0f32, 1894.0f32, 2.25f32);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.set_pixel_scale(scale);
    let mut now = 0.0;
    let _ = app.frame_passes(now);
    app.harness().click(Page::Controls);
    for _ in 0..60 { now += 16.0; let _ = app.frame_passes(now); }
    app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 24.0);
    now += 16.0;
    let (frame, bg) = app.frame_passes(now).unwrap();
    let frame = frame.resolved(scale);
    println!("background {bg:?}");
    for (r, pass) in frame.damage.iter().zip(&frame.passes) {
        let damage = ((r.x1 - r.x0) * (r.y1 - r.y0)) as f64;
        let mut rows = Vec::new();
        for op in &pass.ops {
            if let PaintOp::Quad { bounds, background, border, radius, opacity, .. } = op {
                let x0 = (bounds.x * scale).max(r.x0 as f32); let y0 = (bounds.y * scale).max(r.y0 as f32);
                let x1 = (bounds.right() * scale).min(r.x1 as f32); let y1 = (bounds.bottom() * scale).min(r.y1 as f32);
                let area = ((x1 - x0).max(0.0) * (y1 - y0).max(0.0)) as f64;
                rows.push((area, format!("{:>5.1}%  {:?} bg {:?} border {:?} radius {:?} opacity {opacity}", 100.0 * area / damage, (bounds.x, bounds.y, bounds.width, bounds.height), background.as_ref().map(|b| format!("{b:?}").chars().take(60).collect::<String>()), border, radius)));
            }
        }
        let total: f64 = rows.iter().map(|r| r.0).sum();
        println!("damage {r:?}: {:.2} Mpx, quads {} covering {:.2} Mpx ({:.2}x)", damage / 1e6, rows.len(), total / 1e6, total / damage);
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, line) in rows.iter().take(15) { println!("{line}"); }
    }
}
