//! Phase H (`STYLING.md` §4.3.6): sticky within the nearest scroll
//! container, as a paint-time offset: drawing, hit testing and the
//! accessibility bounds follow it, layout does not, and every frame equals
//! a full repaint.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    List,
    Header,
    Section(u8),
    Title(u8),
    Row(u8),
}
impl Names<kind::Id> for Ids {}

fn app(view: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> + 'static) -> WebApp {
    let mut app = WebApp::rx(300.0, 400.0, view);
    app.check_frames();
    app.frame(0.0);
    app
}

fn scroll(app: &mut WebApp, dy: f32, now: &mut f64) {
    app.harness().scroll(Ids::List, dy);
    *now += 16.0;
    app.frame(*now);
}

#[test]
fn a_sticky_header_holds_at_the_top_while_its_list_scrolls() {
    let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = clicks.clone();
    let mut app = app(move |_| {
        let seen = seen.clone();
        column()
            .id(Ids::List)
            .w(px(200.0))
            .h(px(100.0))
            .overflow_y_scroll()
            .item(column().id(Ids::Header).role(Role::Button).aria_label(craft_ui::rx::Text::fixed("Header")).h(px(20.0)).bg(rgb(0x1e293b)).sticky_top(0.0).on_click(move |_| seen.set(seen.get() + 1)), |it| it.flex_shrink_0())
            .children((0..10).map(|i| column().id(Ids::Row(i)).h(px(30.0)).bg(rgb(0xe2e8f0))))
            .into()
    });
    let mut now = 0.0;
    assert_eq!(app.harness().bounds(Ids::Header).y, 0.0);
    scroll(&mut app, 50.0, &mut now);
    assert_eq!(app.harness().bounds(Ids::Row(0)).y, 20.0 - 50.0, "the rows scroll");
    assert_eq!(app.harness().bounds(Ids::Header).y, 0.0, "the header holds at the top");
    app.harness().click((100.0, 10.0));
    assert_eq!(clicks.get(), 1, "and is hit where it shows, over the rows scrolled under it");
    let node = app.harness().accessibility().into_iter().find(|n| n.name == "Header").expect("exposed");
    assert_eq!((node.bounds.y, node.bounds.height), (0.0, 20.0), "its accessibility bounds follow it");
    scroll(&mut app, -50.0, &mut now);
    assert_eq!(app.harness().bounds(Ids::Header).y, 0.0, "back where it was laid out");
}

#[test]
fn a_sticky_title_leaves_with_its_section() {
    let mut app = app(|_| {
        let section = |n: u8| {
            column()
                .id(Ids::Section(n))
                .item(column().id(Ids::Title(n)).h(px(20.0)).bg(rgb(0x0f172a)).sticky_top(0.0), |it| it.flex_shrink_0())
                .children((0..3).map(move |i| column().h(px(30.0)).bg(rgb(0xf1f5f9)).id(Ids::Row(n * 10 + i))))
        };
        column().id(Ids::List).w(px(200.0)).h(px(100.0)).overflow_y_scroll().child(section(0)).child(section(1)).into()
    });
    let mut now = 0.0;
    // Each section is 20 + 90 = 110 tall.
    scroll(&mut app, 40.0, &mut now);
    assert_eq!(app.harness().bounds(Ids::Title(0)).y, 0.0, "held at the top inside its section");
    scroll(&mut app, 60.0, &mut now);
    // Scrolled 100: the first section ends at 10 in view; its title is
    // pushed up with it, not over the next one.
    assert_eq!(app.harness().bounds(Ids::Title(0)).y, -10.0, "its section's end takes it up");
    assert_eq!(app.harness().bounds(Ids::Title(1)).y, 10.0, "the next title is laid out below");
    scroll(&mut app, 30.0, &mut now);
    assert_eq!(app.harness().bounds(Ids::Title(1)).y, 0.0, "and holds in turn");
}
