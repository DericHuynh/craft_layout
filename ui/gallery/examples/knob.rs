use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
fn knob(app: &mut WebApp) -> Option<f32> {
    let b = app.harness().bounds(craft_ui::app::Target::IdText("Ids::Locked"));
    let scene = app.harness().paint();
    scene.ops.iter().find_map(|op| match op { craft_ui::render::PaintOp::Quad { bounds, .. } if bounds.width == 16.0 && (bounds.y - b.y - 1.78).abs() < 0.5 && bounds.x < b.x + 40.0 => Some(bounds.x - b.x), _ => None })
}
fn main() {
    for compositing in [false, true] {
        craft_ui::debug::set_compositing(compositing);
        let mut app = WebApp::rx(980.0, 1894.0, craft_ui_gallery::app);
        app.set_pixel_scale(2.25);
        let mut now = 0.0;
        app.frame(now);
        app.harness().click(Page::Controls);
        for _ in 0..20 { now += 16.0; app.frame(now); }
        let before = knob(&mut app);
        app.harness().click("Edit profile");
        for _ in 0..40 { now += 16.0; app.frame(now); }
        let open = knob(&mut app);
        app.harness().press(craft_ui::prelude::Key::Escape);
        let mut seq = Vec::new();
        for _ in 0..40 { now += 16.0; app.frame(now); seq.push(knob(&mut app)); }
        seq.dedup();
        println!("compositing {compositing}: before {before:?} open {open:?} closing {seq:?}");
    }
}
