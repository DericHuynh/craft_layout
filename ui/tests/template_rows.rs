//! Template rows (`for_each_in(..).template`): one view every row shares,
//! its rules and handlers run as the row they are for.

use craft_ui::prelude::*;
use craft_ui::events::{DragData, Key};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn a_template_rows_handlers_run_as_its_row() {
    let mut app = Harness::rx(400.0, 2000.0, move |cx| {
        let items = cx.keyed::<u32, i32>();
        for k in 0..6u32 { cx.insert(items, k, k as i32 * 10); }
        let clicked = cx.input(None::<(u32, i32)>);
        let hovered = cx.input(0u32);
        let list = for_each_in(cx.filter(items, |_, _| true)).template(move |Template { item, .. }| {
            text(move |cx| Text::data(format!("row {}:{}", item.key(), cx[item])))
                .on(Click, move |cx, _| { let v = cx[item]; cx[clicked] = Some((item.key(), v)); })
                .on(Hover, move |cx, on| if *on { cx[hovered] = item.key() })
                .into()
        });
        column()
            .child(text(move |cx| Text::data(match cx[clicked] { Some((k, v)) => format!("clicked {k}:{v}"), None => "none".into() })))
            .child(list)
            .into()
    });
    assert!(app.texts().contains(&"none".to_string()));
    app.click("row 3:30");
    assert!(app.texts().contains(&"clicked 3:30".to_string()), "{:?}", app.texts());
    app.click("row 5:50");
    assert!(app.texts().contains(&"clicked 5:50".to_string()), "{:?}", app.texts());
}

#[test]
fn one_drag_site_uses_the_captured_key_and_retires_only_that_capture() {
    let built = Rc::new(Cell::new(0));
    let previews = Rc::new(RefCell::new(Vec::new()));
    let drops = Rc::new(RefCell::new(Vec::new()));
    let (builds, rendered, received) = (built.clone(), previews.clone(), drops.clone());
    let mut app = Harness::rx(500., 360., move |cx| {
        let items = cx.keyed::<u32, &'static str>();
        for (key, name) in [(1, "Alpha"), (2, "Beta"), (3, "Gamma")] {
            cx.insert(items, key, name);
        }
        let list = for_each_in(cx.filter(items, |_, _| true)).template(move |Template { item, .. }| {
            builds.set(builds.get() + 1);
            let rendered = rendered.clone();
            text(move |cx| Text::data(cx[item])).h(px(40.))
                .drag_data(move |cx| DragData::Text(format!("{} {}", item.key(), cx[item])))
                .drag_preview(move |_, data| {
                    let [DragData::Text(value)] = data else { panic!("one text offer") };
                    rendered.borrow_mut().push((item.key(), value.clone()));
                    // This executes later as a binding in the portal, when
                    // neither the template nor the drag handler is running.
                    text(move |cx| Text::data(format!("Moving {} {}", item.key(), cx[item]))).into()
                }).into()
        });
        column().focusable()
            .on(KeyDown, move |cx, key| {
                let id = match key.key { Key::Backspace => 1, Key::Delete => 2, _ => return };
                cx.remove(items, &id);
            })
            .on(Dropped, move |_, event| if let DragData::Text(name) = &event.data {
                received.borrow_mut().push(name.clone());
            })
            .child(list)
            .child(column().h(px(100.)).child(Text::data("Drop here")))
            .into()
    });
    assert_eq!(built.get(), 1, "all three rows share the template");
    let from = app.bounds("Beta").center();
    let over = app.bounds("Gamma").center();
    app.pointer_down(from).pointer_move(over, true);
    assert_eq!(app.in_state("Beta", State::Dragging), Some(true));
    assert_eq!(app.in_state("Gamma", State::Dragging), Some(false));
    app.press(Key::Backspace);
    assert!(!app.exists("Alpha"));
    assert!(app.texts().contains(&"Moving 2 Beta".to_string()));
    app.press(Key::Delete);
    assert!(!app.exists("Beta"));
    assert!(!app.texts().contains(&"Moving 2 Beta".to_string()));
    let to = app.bounds("Drop here").center();
    app.pointer_up(to);
    assert!(drops.borrow().is_empty(), "a retired row cannot deliver a drop");
    app.drag("Gamma", to);
    assert_eq!(built.get(), 1);
    assert_eq!(*previews.borrow(), [(2, "2 Beta".to_string()), (3, "3 Gamma".to_string())]);
    assert_eq!(drops.borrow().as_slice(), ["3 Gamma"]);
}
