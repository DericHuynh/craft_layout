//! Context for values that borrow their scope (`provide_scoped` /
//! `with_scoped`): the spike for handles that aren't `'static`.

use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::reactive::ScopedKey;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Save,
}

impl craft_ui::name::IdKey for Ids {}


struct Toasts;
impl ScopedKey for Toasts {
    type Value<'a> = Notifications<'a>;
}

/// A marker for a plain borrowed value, to test shadowing.
struct Label;
impl ScopedKey for Label {
    type Value<'a> = &'a str;
}

/// Deep inside the tree, a button pushes a notification it found in context.
fn deep_button<'a>(cx: Cx<'a>) -> View<'a> {
    cx.with_scoped::<Toasts, _>(|list| {
        Button::new().id(Ids::Save).label("Save").on_click(move |_| list.push(Notification::success("Saved").autohide(None))).into_view()
    })
    .unwrap_or_else(View::empty)
}

#[test]
fn a_nested_component_reaches_a_scoped_handle() {
    let (_root, ()) = root(|cx| {
        let list = cx.notifications();
        cx.provide_scoped::<Toasts>(list);
        let view = column()
            .child(scoped(|cx| column().child(scoped(|cx| deep_button(cx))).into_view()))
            .child(Toaster::new(list))
            .into_view();
        let mut app = Harness::mount(cx, 600.0, 400.0, view);
        app.click("Save");
        app.advance(500.0);
        assert_eq!(list.len(), 1);
        assert!(app.exists("Saved"));
    });
}

#[test]
fn the_nearest_provider_wins_and_absence_is_none() {
    let (_root, ()) = root(|cx| {
        assert!(cx.with_scoped::<Label, _>(|_| ()).is_none(), "nothing provided");
        let outer: &str = cx.alloc(String::from("outer"));
        cx.provide_scoped::<Label>(cx.alloc(outer));
        let seen = cx.alloc(core::cell::RefCell::new(Vec::new()));
        let view = scoped(move |inner| {
            let name: &str = inner.alloc(String::from("inner"));
            inner.provide_scoped::<Label>(inner.alloc(name));
            inner.with_scoped::<Label, _>(|label| seen.borrow_mut().push(label.to_string()));
            View::empty()
        });
        let _app = Harness::mount(cx, 100.0, 100.0, view);
        cx.with_scoped::<Label, _>(|label| seen.borrow_mut().push(label.to_string()));
        assert_eq!(*seen.borrow(), ["inner", "outer"]);
    });
}
