//! Several windows on one thread (`craft_ui::window::Window`): each keeps
//! its own tree, reactive state, focus and clock; using one does not
//! disturb another, and closing one leaves the others working.

use craft_ui::rx::components::Button;
use craft_ui::rx::prelude::*;
use craft_ui::rx::text_input::TextInput;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Count, Plus, Field, Value }
impl IdKey for Ids {}

fn counter(start: u32) -> Harness {
    Harness::rx(300.0, 200.0, move |cx| {
        let n = cx.input(start);
        let draft = cx.input(String::new());
        column()
            .child(text(move |cx| cx[n].to_string()).id(Ids::Count))
            .child(Button::new("+").id(Ids::Plus).on_click(move |cx| cx.ctx()[n] += 1))
            .child(TextInput::new(draft).id(Ids::Field))
            .child(text(move |cx| cx[draft].clone()).id(Ids::Value))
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
