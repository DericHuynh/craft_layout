//! Leave a page and come back, checking every frame against a full repaint.
use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
fn main() {
    for (w, h) in [(448.0f32, 811.0f32), (1280.0, 820.0)] {
        let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
        app.check_frames();
        let mut now = 0.0;
        app.frame(now);
        for page in [Page::Controls, Page::Dashboard, Page::Controls, Page::Tasks, Page::Controls, Page::Lists, Page::Dashboard] {
            app.harness().click(page);
            for _ in 0..30 { now += 16.0; app.frame(now); }
            println!("{w}x{h} {page:?}: frames check out");
        }
    }
}
