use craft_ui::web::WebApp;
use craft_ui_gallery::Page;
fn main() {
    let mut app = WebApp::rx(448.0, 811.0, craft_ui_gallery::app);
    let mut now = 0.0;
    app.frame(now);
    let mut wait = |app: &mut WebApp, n: usize| for _ in 0..n { now += 16.0; app.frame(now); };
    let show = |app: &mut WebApp, when: &str| {
        let ids = ["#Ids::Prev", "#Ids::Next", "#Ids::Reload"];
        let b: Vec<String> = ids.iter().map(|id| { let b = app.harness().bounds(*id); format!("{:.1},{:.1} {:.1}x{:.1}", b.x, b.y, b.width, b.height) }).collect();
        println!("{when:28} {b:?}");
        let report = app.harness().inspect(craft_ui::app::Target::IdText("Ids::Reload"));
        for line in report.lines().filter(|l| l.contains("bounds") || l.contains("style") || l.contains("state") || l.starts_with("0:") || l.starts_with("1:")).take(8) { println!("    {line}"); }
    };
    app.harness().click(Page::Data);
    wait(&mut app, 200);
    show(&mut app, "first visit");
    app.harness().click(Page::Dashboard);
    wait(&mut app, 200);
    app.harness().click(Page::Data);
    wait(&mut app, 5);
    show(&mut app, "revisit");
    wait(&mut app, 200);
    show(&mut app, "revisit, later");
    app.harness().hover("#Ids::Reload");
    wait(&mut app, 5);
    show(&mut app, "after hovering Refresh");
}
