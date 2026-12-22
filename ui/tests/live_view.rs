//! A changed parent subsumes a pending child rebuild.
#![cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[name(Id)]
enum Part {
    Action,
    Count,
    Message,
}

#[test]
fn structural_reload_keeps_the_outer_model_and_retires_children_first() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let events = log.clone();
    let revision = Rc::new(Cell::new("Old"));
    let message = revision.clone();
    let mut app = Harness::rx(400., 300., move |cx| {
        let clicks = cx.input(0);
        column()
            .child(text(move |cx| Text::data(cx[clicks].to_string())).id(Part::Count))
            .child(live_view(move |cx| {
                events.borrow_mut().push("open parent");
                let drop_parent = events.clone();
                cx.on_cleanup(move |_| drop_parent.borrow_mut().push("drop parent"));
                let events = events.clone();
                let message = message.clone();
                column()
                    .child(
                        Button::new(Text::untranslated("Add"))
                            .id(Part::Action)
                            .on_click(move |cx| cx[clicks] += 1),
                    )
                    .child(live_view(move |cx| {
                        events.borrow_mut().push("open child");
                        let events = events.clone();
                        cx.on_cleanup(move |_| events.borrow_mut().push("drop child"));
                        label(Text::untranslated(message.get()))
                            .id(Part::Message)
                            .into()
                    }))
                    .into()
            }))
            .into()
    });
    app.click(Part::Action);
    assert_eq!(app.text(Part::Message), "Old");
    revision.set("New");
    craft_planes::hot::request_reload();
    assert_eq!(app.text(Part::Message), "New");
    assert_eq!(app.text(Part::Count), "1");
    assert_eq!(
        *log.borrow(),
        [
            "open parent",
            "open child",
            "drop child",
            "drop parent",
            "open parent",
            "open child"
        ]
    );
    app.click(Part::Action);
    assert_eq!(app.text(Part::Count), "2");
    drop(app);
    assert_eq!(log.borrow().len(), 8);
}
