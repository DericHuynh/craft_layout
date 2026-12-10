//! Template rows (`for_each_in(..).template`): one view every row shares,
//! its rules and handlers run as the row they are for.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test.

use craft_ui::prelude::*;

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
