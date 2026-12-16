//! The cost of one scroll input on the ticket list (before any frame).
use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
use std::time::Instant;
fn main() {
    let mut app = WebApp::rx(448.0, 811.0, craft_ui_gallery::app);
    app.frame(0.0);
    app.harness().click(Page::Lists);
    let mut now = 0.0;
    for _ in 0..30 { now += 16.0; app.frame(now); }
    let mut times = Vec::new();
    for i in 0..40 {
        let t = Instant::now();
        let request = craft_ui::remote::request(1, "input", craft_ui::json::Value::object([("input", craft_ui::json::Value::str("scroll:#Ids::Tickets:24"))]));
        let reply = craft_ui::remote::respond(app.harness(), &request);
        let input = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        now += 16.0;
        app.frame(now);
        let frame = t.elapsed().as_secs_f64() * 1e3;
        if i < 6 || i % 10 == 0 { times.push(format!("{input:.2}+{frame:.2}{}", if reply.contains("\"result\"") { "" } else { "!" })); }
    }
    println!("input+frame ms: {times:?}");
}
