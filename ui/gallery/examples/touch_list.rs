use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
fn main() {
    let (w, h) = (980.0f32, 1814.0f32);
    let mut app = WebApp::rx(w, h, craft_ui_gallery::app);
    app.frame(0.0);
    app.harness().click(Page::Lists);
    let mut now = 0.0;
    for _ in 0..30 { now += 16.0; app.frame(now); }
    let list = app.harness().bounds("#Ids::Tickets");
    let (x, y) = (list.x + list.width / 2.0, list.y + list.height * 0.7);
    let first = |app: &mut WebApp| app.harness().texts().into_iter().find(|t| t.starts_with("Ticket")).unwrap_or_default();
    println!("before: {:?}", first(&mut app));

    app.touch(1, x, y, now);
    for k in 1..=10 { now += 16.0; app.touch(0, x, y - 25.0 * k as f32, now); app.frame(now); }
    app.touch(2, x, y - 250.0, now);
    for _ in 0..60 { now += 16.0; app.frame(now); }
    println!("after: {:?}", first(&mut app));
    // And the page itself, on the Controls page.
    app.harness().click(Page::Controls);
    for _ in 0..30 { now += 16.0; app.frame(now); }
    let probe = |app: &mut WebApp| app.harness().bounds(craft_ui_gallery::Page::Controls).y;
    let _ = probe;
    let top = app.harness().bounds("Edit profile").y;
    app.touch(1, w * 0.7, h * 0.7, now);
    for k in 1..=10 { now += 16.0; app.touch(0, w * 0.7, h * 0.7 - 30.0 * k as f32, now); app.frame(now); }
    app.touch(2, w * 0.7, h * 0.7 - 300.0, now);
    for _ in 0..60 { now += 16.0; app.frame(now); }
    println!("controls page moved by {}", top - app.harness().bounds("Edit profile").y);
}
