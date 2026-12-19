use craft_ui::components::{CloseReason, Edge};
use craft_ui::input::{Host, Input};
use craft_ui::motion::Motion;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Binding, Button, Sheet};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Ids { Open, Sheet, Scroller, Position }
impl Names<kind::Id> for Ids {}

fn swipe(app: &mut Harness, target: Ids, dx: f32, dy: f32) {
    app.send(Input::TouchDrag(target.into(), dx, dy)).unwrap();
}

#[test]
fn a_sheet_dismisses_only_with_a_deliberate_swipe_towards_its_edge() {
    for (edge, dx, dy) in [(Edge::Left, -180.0, 0.0), (Edge::Right, 180.0, 0.0), (Edge::Top, 0.0, -180.0), (Edge::Bottom, 0.0, 180.0)] {
        env::set(env::ReducedMotion, false);
        let requested = Rc::new(Cell::new(0));
        let heard = requested.clone();
        let mut app = Harness::rx(600.0, 520.0, move |cx| {
            let open = cx.input(false);
            column()
                .child(Button::new(Text::untranslated("Open sheet")).id(Ids::Open).on_click(move |cx| cx[open] = true))
                .child(Sheet::new(open).id(Ids::Sheet).edge(edge).size(px(220.0)).title(Text::untranslated("Controls"))
                    .on_close_request(move |_, reason| {
                        assert_eq!(reason, CloseReason::Swipe);
                        heard.set(heard.get() + 1);
                        true
                    }))
                .into()
        });
        app.click(Ids::Open).advance(Motion::Dialog.ms());
        swipe(&mut app, Ids::Sheet, -dx, -dy);
        swipe(&mut app, Ids::Sheet, dx * 0.2, dy * 0.2);
        assert_eq!(requested.get(), 0, "{edge:?}");
        assert!(app.exists(Role::Dialog.labeled("Controls")));
        swipe(&mut app, Ids::Sheet, dx, dy);
        assert_eq!(requested.get(), 1, "{edge:?}");
        assert!(!app.exists(Role::Dialog.labeled("Controls")));
        assert!(app.exists(Ids::Sheet), "the closed sheet paints its exit");
        assert!(app.is_focused(Ids::Open));
        app.advance(Motion::Dialog.ms());
        assert!(!app.exists(Ids::Sheet));
    }
}

#[test]
fn a_nested_scroll_region_consumes_the_swipe_until_the_next_touch() {
    env::set(env::ReducedMotion, true);
    let mut app = Harness::rx(600.0, 520.0, |cx| {
        let offset = cx.input((0.0f32, 0.0f32));
        column()
            .child(text(move |cx| Text::data(format!("{}", cx[offset].1))).id(Ids::Position))
            .child(Sheet::new(Binding::own(true)).id(Ids::Sheet).edge(Edge::Bottom).title(Text::untranslated("Controls"))
                .content_element(move |_| {
                    column().id(Ids::Scroller).h(px(160.0)).scroll_y().scroll_offset(offset)
                        .child(column().h(px(720.0)))
                }))
            .into()
    });
    app.scroll(Ids::Scroller, 140.0);
    assert_eq!(app.text(Ids::Position), "140");
    swipe(&mut app, Ids::Scroller, 0.0, 200.0);
    assert_eq!(app.text(Ids::Position), "0");
    assert!(app.exists(Role::Dialog.labeled("Controls")), "one gesture remains a scroll even after it reaches the boundary");
    swipe(&mut app, Ids::Scroller, 0.0, 200.0);
    assert!(!app.exists(Ids::Sheet), "the next outward swipe can dismiss and reduced motion clears its paint immediately");
    env::set(env::ReducedMotion, false);
}

#[test]
fn a_controlled_sheet_can_keep_itself_open_after_a_swipe_request() {
    env::set(env::ReducedMotion, true);
    let requested = Rc::new(Cell::new(0));
    let heard = requested.clone();
    let mut app = Harness::rx(600.0, 520.0, move |_| {
        Sheet::new(Binding::split(|_| true, move |_, next| {
            assert!(!next);
            heard.set(heard.get() + 1);
        })).id(Ids::Sheet).title(Text::untranslated("Controls")).into()
    });
    swipe(&mut app, Ids::Sheet, 180.0, 0.0);
    assert_eq!(requested.get(), 1);
    assert!(app.exists(Role::Dialog.labeled("Controls")), "the controlled binding refused the requested state");
    env::set(env::ReducedMotion, false);
}
