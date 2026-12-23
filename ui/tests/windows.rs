//! Several windows on one thread (`craft_ui::window::Window`): each keeps
//! its own tree, reactive state, focus and clock; using one does not
//! disturb another, and closing one leaves the others working.

use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Count, Plus, Field, Value }
impl Names<kind::Id> for Ids {}

fn counter(start: u32) -> Harness {
    Harness::rx(300.0, 200.0, move |cx| {
        let n = cx.input(start);
        let draft = cx.input(String::new());
        column()
            .child(text(move |cx| Text::data(cx[n].to_string())).id(Ids::Count))
            .child(Button::new(Text::untranslated("+")).id(Ids::Plus).on_click(move |cx| cx[n] += 1))
            .child(TextInput::new(draft).id(Ids::Field))
            .child(text(move |cx| Text::data(cx[draft].clone())).id(Ids::Value))
            .into()
    })
}

#[test]
fn two_windows_on_one_thread_keep_their_own_state() {
    let mut a = counter(0);
    let mut b = counter(100);
    a.click(Ids::Plus);
    b.click(Ids::Plus).click(Ids::Plus);
    a.click(Ids::Field).type_text("in a");
    b.click(Ids::Field).type_text("in b");
    a.type_text("!");
    assert_eq!((a.text(Ids::Count), b.text(Ids::Count)), (String::from("1"), String::from("102")));
    assert_eq!((a.text(Ids::Value), b.text(Ids::Value)), (String::from("in a!"), String::from("in b")), "each window kept its own focus");
    a.advance(500.0);
    drop(b);
    a.click(Ids::Plus);
    assert_eq!(a.text(Ids::Count), "2", "closing one window leaves the other working");
    let c = counter(7);
    assert_eq!((a.text(Ids::Count), c.text(Ids::Count)), (String::from("2"), String::from("7")));
}

/// The app opens a second window (`window::open_window`); the host opens
/// it from `take_window_requests`. Each window's close hooks answer for it
/// alone: the editor with unsaved text refuses, the other closes.
#[test]
fn an_app_opens_a_window_whose_close_hooks_are_its_own() {
    use craft_ui::web::WebApp;
    use craft_ui::window::{open_window, take_window_requests};
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Win { Open, Dirty }
    impl Names<kind::Id> for Win {}
    let mut main = WebApp::rx(300.0, 200.0, |cx| {
        let dirty = cx.input(false);
        cx.on_close_request(move |cx| !cx[dirty]);
        column()
            .child(Button::new(Text::untranslated("Open")).id(Win::Open).on_click(|_| open_window("Inspector", (200.0, 150.0), |_| column().child(label(Text::untranslated("inspector"))).into())))
            .child(Button::new(Text::untranslated("Edit")).id(Win::Dirty).on_click(move |cx| cx[dirty] = true))
            .into()
    });
    assert!(take_window_requests().is_empty());
    main.harness().click(Win::Open).click(Win::Dirty);
    let requests = take_window_requests();
    assert_eq!(requests.iter().map(|r| (r.title.as_str(), r.size)).collect::<Vec<_>>(), [("Inspector", (200.0, 150.0))]);
    let request = requests.into_iter().next().unwrap();
    let mut inspector = WebApp::rx(request.size.0, request.size.1, request.app);
    assert!(inspector.harness().texts().iter().any(|t| t == "inspector"));
    assert!(inspector.request_close(), "the inspector has no hook: it closes");
    assert!(!main.request_close(), "the main window's hook refuses: unsaved edits");
    drop(inspector);
    main.harness().click(Win::Open);
    assert_eq!(take_window_requests().len(), 1, "the main window works after the other closed");
}

/// A handler's id names a place of its own window. Another window's there
/// takes no event of another type.
#[test]
fn a_handlers_id_reaches_no_other_handler_of_another_window() {
    use craft_ui::rx::HandlerId;
    use std::{cell::Cell, rc::Rc};
    thread_local! { static ID: Cell<Option<HandlerId<String>>> = const { Cell::new(None) }; }
    let _a = Harness::rx(100.0, 100.0, |cx| { ID.set(Some(cx.handler(|_, _: &String| ()))); text(|_| Text::data("a")).into() });
    let (called, got) = (Rc::new(Cell::new(true)), Rc::new(Cell::new(0u64)));
    let (said, given) = (called.clone(), got.clone());
    let _b = Harness::rx(100.0, 100.0, move |cx| {
        for _ in 0..8 { let given = given.clone(); cx.handler(move |_, n: &u64| given.set(*n)); }
        let id = ID.get().unwrap();
        said.set(cx.call(id.within(), &String::from("an event of the first window")));
        text(|_| Text::data("b")).into()
    });
    assert_eq!((called.get(), got.get()), (false, 0));
}
