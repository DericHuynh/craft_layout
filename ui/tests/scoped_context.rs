//! Context on the new API (`rx::provide` / `rx::context`): owned values a
//! subtree shares, the nearest provider winning. A scope's handles (a
//! feature store, the toasts) are passed as arguments instead: the
//! architecture's explicit dependencies (`ui/REACTIVE.md`, "a ladder"),
//! so a missing one is a compile error, not a lookup that fails at run time.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::components::Notification;
use craft_ui::rx::components::{Button, Toasts, toaster};
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Save,
    Seen,
    Add,
}

impl Names<kind::Id> for Ids {}

/// Deep inside the tree, a button pushes a notification through the
/// handle it was given.
fn deep_button<'b>(toasts: &'b Toasts<'b>) -> View<'b> {
    Button::new(craft_ui::rx::Text::fixed("Save")).id(Ids::Save).on_click(move |cx| { toasts.push(cx.ctx(), Notification::success("Saved").autohide(None)); }).into()
}

#[test]
fn a_nested_component_reaches_a_handle_passed_down() {
    let mut app = Harness::rx(600.0, 400.0, |cx| {
        let toasts = Toasts::new(cx);
        column()
            .child(view(move |_| column().child(view(move |_| deep_button(toasts))).into()))
            .child(text(move |cx| format!("{}", toasts.len(cx))).id(Ids::Seen))
            .child(toaster(toasts))
            .into()
    });
    app.click(Ids::Save);
    app.advance(500.0);
    assert_eq!(app.text(Ids::Seen), "1");
    assert!(app.exists("Saved"));
}

/// A section's label, shared by context.
struct Section(&'static str);

#[test]
fn the_nearest_provider_wins_and_absence_is_none() {
    assert!(craft_ui::rx::context::<Section>().is_none(), "nothing provided");
    let seen = std::rc::Rc::new(core::cell::RefCell::new(Vec::new()));
    let (s1, s2) = (seen.clone(), seen.clone());
    let mut app = Harness::rx(300.0, 200.0, move |cx| {
        let rows = cx.input(0u32);
        let read = move |into: &std::rc::Rc<core::cell::RefCell<Vec<&'static str>>>| into.borrow_mut().push(craft_ui::rx::context::<Section>().map_or("none", |s| s.0));
        provide(Section("outer"), column()
            .child(view(move |_| { read(&s1); View::empty() }))
            .child(provide(Section("inner"), column()
                // Rows mounted later see what their region was built under.
                .child(each(move |cx| 0..cx[rows], |i: &u32| *i, move |_| { read(&s2); View::empty() }))
                .child(Button::new(craft_ui::rx::Text::fixed("add")).id(Ids::Add).on_click(move |cx| cx[rows] += 1)))))
    });
    app.click(Ids::Add);
    assert_eq!(*seen.borrow(), ["outer", "inner"]);
    assert!(craft_ui::rx::context::<Section>().is_none(), "nothing leaks outside");
}
