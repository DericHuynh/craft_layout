//! A text field of several lines (`TextInput::multiline`), after the kit's
//! `Textarea`.

use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Notes, Caret, Value }
impl Names<kind::Id> for Ids {}

fn notes(submitted: Rc<Cell<u32>>) -> Harness {
    Harness::rx(320.0, 300.0, move |cx| {
        let value = cx.input(String::new());
        let caret = cx.input(0usize);
        let s = submitted.clone();
        column().p_4()
            .child(TextInput::new(value).caret(caret).multiline(4).on_submit(move |_| s.set(s.get() + 1)).id(Ids::Notes))
            .child(text(move |cx| Text::data(cx[caret].to_string())).id(Ids::Caret))
            .child(text(move |cx| Text::data(cx[value].replace('\n', "|"))).id(Ids::Value))
            .into()
    })
}

#[test]
fn enter_starts_a_line_and_a_modifier_submits() {
    let submitted = Rc::new(Cell::new(0));
    let mut app = notes(submitted.clone());
    app.click(Ids::Notes);
    app.type_text("first");
    app.press(Key::Enter);
    app.type_text("second");
    assert_eq!(app.text(Ids::Value), "first|second");
    app.press_with(Key::Enter, Modifiers { control: true, ..Modifiers::default() });
    assert_eq!(submitted.get(), 1);
    assert_eq!(app.text(Ids::Value), "first|second", "a submit adds no line");
}

#[test]
fn up_and_down_move_between_lines_home_and_end_stay_on_one() {
    let mut app = notes(Rc::new(Cell::new(0)));
    app.click(Ids::Notes);
    app.type_text("abc");
    app.press(Key::Enter);
    app.type_text("defgh");
    assert_eq!(app.text(Ids::Caret), "9");
    app.press(Key::Up);
    let up: usize = app.text(Ids::Caret).parse().unwrap();
    assert!(up <= 3, "on the first line: {up}");
    app.press(Key::Down);
    let down: usize = app.text(Ids::Caret).parse().unwrap();
    assert!(down >= 4, "back on the second line: {down}");
    app.press(Key::Home);
    assert_eq!(app.text(Ids::Caret), "4", "the line's start, after the newline");
    app.press(Key::End);
    assert_eq!(app.text(Ids::Caret), "9", "the line's end");
}

/// Ctrl+Home and Ctrl+End go to the text's ends, past its lines.
#[test]
fn ctrl_home_and_end_go_to_the_texts_ends() {
    let mut app = notes(Rc::new(Cell::new(0)));
    app.click(Ids::Notes);
    app.type_text("abc");
    app.press(Key::Enter);
    app.type_text("defgh");
    let ctrl = Modifiers { control: true, ..Modifiers::default() };
    app.press_with(Key::Home, ctrl);
    assert_eq!(app.text(Ids::Caret), "0");
    app.press(Key::End);
    assert_eq!(app.text(Ids::Caret), "3", "End alone stays on its line");
    app.press_with(Key::End, ctrl);
    assert_eq!(app.text(Ids::Caret), "9");
}

#[test]
fn it_is_as_tall_as_its_rows_and_one_line_fields_are_unchanged() {
    let app = notes(Rc::new(Cell::new(0)));
    let tall = app.bounds(Ids::Notes).height;
    assert!(tall >= 80.0, "four lines: {tall}");
    let single = Harness::rx(320.0, 200.0, |cx| {
        let value = cx.input(String::new());
        column().child(TextInput::new(value).id(Ids::Notes)).into()
    });
    assert!(single.bounds(Ids::Notes).height < tall / 2.0);
}
