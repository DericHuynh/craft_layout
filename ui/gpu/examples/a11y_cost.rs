use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
use std::time::Instant;
fn main() {
    let mut app = WebApp::rx(448.0, 811.0, craft_ui_gallery::app);
    app.frame(0.0);
    for page in [Page::Controls, Page::Lists, Page::Dashboard] {
        app.harness().click(page);
        app.harness().advance(500.0);
        let _ = app.frame(600.0);
        let t = Instant::now();
        let mut len = 0;
        for _ in 0..20 { len = app.accessibility_json().len(); }
        println!("{page:?}: {:.2} ms per build, {} KB", t.elapsed().as_secs_f64() * 1e3 / 20.0, len / 1024);
    }
}
