//! A patch can change what a callback computes without touching its inputs.
#![cfg(all(debug_assertions, feature = "hot-reload", not(target_family = "wasm")))]

use craft_ui::{
    prelude::*,
    rx::{self, components::Button},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Counter;
impl Names<kind::Id> for Counter {}

#[test]
fn reload_refreshes_mounted_rules_and_preserves_the_edited_count() {
    // This stand-in for new code is intentionally outside the reactive graph.
    let revision = Rc::new(Cell::new(false));
    let code = revision.clone();
    let mut app = Harness::rx(320., 200., move |cx| {
        let revised = cx.alloc_owned(code);
        let count = cx.input(1);
        let words = cx.input([String::from("Original"), String::from("Revised")]);
        column()
            .child(
                rx::button()
                    .id(Counter)
                    .style_with(move |_, s| s.h(px(if revised.get() { 48. } else { 32. })))
                    .aria_label_with(move |_| {
                        Text::untranslated(if revised.get() { "Total" } else { "Increment" })
                    })
                    .disabled(move |_| revised.get())
                    .on(Click, move |cx, _| cx[count] += 1)
                    .child(text(move |cx| {
                        let factor = if revised.get() { 10 } else { 1 };
                        Text::data((factor * cx[count]).to_string())
                    })),
            )
            .child(rx::text_of(move |cx| {
                &cx[words][usize::from(revised.get())]
            }))
            .child(
                Button::blank()
                    .label_with(move |_| {
                        Text::untranslated(if revised.get() { "Following" } else { "Follow" })
                    })
                    .pressed(move |_| revised.get()),
            )
            .into()
    });

    app.click(Counter);
    revision.set(true);
    assert_eq!(app.texts(), ["2", "Original", "Follow"]);
    assert_eq!(app.bounds(Counter).height, 32.);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.name == "Increment" && !n.disabled)
    );

    craft_planes::hot::request_reload();
    assert_eq!(app.texts(), ["20", "Revised", "Following"]);
    assert_eq!(app.bounds(Counter).height, 48.);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.name == "Total" && n.disabled)
    );
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.name == "Following" && n.checked == Some(true))
    );

    revision.set(false);
    craft_planes::hot::request_reload();
    assert_eq!(app.texts(), ["2", "Original", "Follow"]);
    app.click(Counter);
    assert_eq!(app.texts(), ["3", "Original", "Follow"]);
}
