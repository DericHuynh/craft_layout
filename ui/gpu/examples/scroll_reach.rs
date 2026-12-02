//! How many 24 px wheel steps each gallery page scrolls before it stops,
//! at the phone sizes the benchmark meets.
use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
fn main() {
    for (w, h) in [(448.0f32, 843.0f32), (980.0, 1814.0)] {
        for page in Page::ALL {
            let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
            app.set_pixel_scale(2.25);
            let mut now = 0.0;
            let _ = app.frame_passes(now);
            app.harness().click(page);
            for _ in 0..40 { now += 16.0; let _ = app.frame_passes(now); }
            let mut moved = 0;
            for _ in 0..400 {
                app.harness().scroll(craft_ui::app::Target::Point(w * 0.6, h * 0.5), 24.0);
                now += 16.0;
                if app.frame_passes(now).is_some_and(|(f, _)| !f.damage.is_empty() || !f.layers.is_empty()) { moved += 1; } else { break; }
            }
            println!("{w}x{h} {page:?}: {moved} steps");
            if page == Page::Lists {
                let mut moved = 0;
                for _ in 0..400 {
                    app.harness().scroll("#Ids::Tickets", 24.0);
                    now += 16.0;
                    if app.frame_passes(now).is_some_and(|(f, _)| !f.damage.is_empty() || !f.layers.is_empty()) { moved += 1; } else { break; }
                }
                println!("{w}x{h} Lists ticket list: {moved} steps");
            }
        }
    }
}
