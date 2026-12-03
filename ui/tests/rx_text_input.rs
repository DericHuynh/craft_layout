//! The text field on the new API (`craft_ui::rx::text_input`), through the
//! host API a browser drives: typing, caret and word moves, selection,
//! clipboard, composition, grapheme deletion, undo; and the size the old
//! field had (checked side by side until the old kit was deleted).

use craft_ui::prelude::{Key, Modifiers};
use craft_ui::rx::prelude::*;
use craft_ui::rx::text_input::TextInput;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Root, Field, Value }
impl IdKey for Ids {}

fn none() -> Modifiers { Modifiers::default() }
fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }
fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }

fn field(initial: &'static str) -> WebApp {
    let mut web = WebApp::rx(400.0, 200.0, move |cx| {
        let value = cx.input(String::from(initial));
        column().id(Ids::Root).p_4()
            .child(TextInput::new(value).placeholder("Your name").id(Ids::Field))
            .child(div().id(Ids::Value).child(text(move |cx| cx[value].clone())))
            .into()
    });
    web.frame(16.0);
    web
}

fn value(web: &mut WebApp) -> String { web.harness().text(Ids::Value) }

#[test]
fn typing_moving_and_deleting() {
    let mut web = field("");
    let n = web.harness().bounds(Ids::Field);
    assert_eq!((n.width, n.height), (368.0, 38.0), "the old field's size");
    web.harness().click(Ids::Field);
    for c in "héllo".chars() { web.key_down(Key::Char(c), none()); }
    assert_eq!(value(&mut web), "héllo");
    web.key_down(Key::Backspace, none());
    assert_eq!(value(&mut web), "héll");
    web.key_down(Key::Home, none());
    web.key_down(Key::Delete, none());
    assert_eq!(value(&mut web), "éll");
    web.key_down(Key::End, none());
    web.key_down(Key::Space, none());
    for c in "two words".chars() { web.key_down(if c == ' ' { Key::Space } else { Key::Char(c) }, none()); }
    web.key_down(Key::Left, ctrl());
    web.key_down(Key::Char('X'), none());
    assert_eq!(value(&mut web), "éll two Xwords", "word moves");
}

#[test]
fn selection_clipboard_and_undo() {
    let mut web = field("hello world");
    web.harness().click(Ids::Field);
    web.key_down(Key::End, none());
    for _ in 0..5 { web.key_down(Key::Left, shift()); }
    assert_eq!(web.copy_text().as_deref(), Some("world"));
    assert_eq!(web.cut_text().as_deref(), Some("world"));
    assert_eq!(value(&mut web), "hello ");
    web.paste("there");
    assert_eq!(value(&mut web), "hello there");
    web.key_down(Key::Char('z'), ctrl());
    assert_eq!(value(&mut web), "hello ", "undo takes back the paste");
    web.key_down(Key::Char('z'), ctrl());
    assert_eq!(value(&mut web), "hello world", "and the cut");
    web.key_down(Key::Char('z'), Modifiers { control: true, shift: true, ..Modifiers::default() });
    assert_eq!(value(&mut web), "hello ", "redo");
    web.key_down(Key::Char('a'), ctrl());
    web.key_down(Key::Char('Z'), none());
    assert_eq!(value(&mut web), "Z", "typing replaces the selection");
}

#[test]
fn composition_and_graphemes() {
    let mut web = field("hi ");
    web.harness().click(Ids::Field);
    web.key_down(Key::End, none());
    web.compose("にほ");
    assert_eq!(value(&mut web), "hi ", "composing text is shown, not yet the value");
    assert!(web.harness().texts().iter().any(|t| t.contains("hi にほ")), "shown at the caret: {:?}", web.harness().texts());
    web.commit("日本");
    assert_eq!(value(&mut web), "hi 日本");
    web.paste(" 👨‍👩‍👧‍👦");
    web.key_down(Key::Backspace, none());
    assert_eq!(value(&mut web), "hi 日本 ", "one Backspace, one family");
}

/// Enter submits what the field shows: a composition the input method left
/// open (a phone keyboard mid-word) is committed first, as in a native
/// field, and only once.
#[test]
fn enter_commits_an_open_composition_before_submitting() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let s = submitted.clone();
    let mut web = WebApp::rx(400.0, 200.0, move |cx| {
        let s = s.clone();
        let value = cx.input(String::new());
        column().id(Ids::Root).p_4()
            .child(TextInput::new(value).id(Ids::Field).on_submit(move |cx| { s.borrow_mut().push(cx[value].clone()); cx[value] = String::new(); }))
            .child(div().id(Ids::Value).child(text(move |cx| cx[value].clone())))
            .into()
    });
    web.frame(16.0);
    web.harness().click(Ids::Field);
    web.compose("Eggs");
    web.key_down(Key::Enter, none());
    assert_eq!(*submitted.borrow(), ["Eggs"]);
    assert_eq!(value(&mut web), "", "cleared by the submit");
    assert!(!web.harness().texts().iter().any(|t| t.contains("Eggs")), "no composition left behind: {:?}", web.harness().texts());
}
