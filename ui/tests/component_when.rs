//! A kit component's `.when` takes what an element's does (states, a
//! group's states, combinations, a `bool`) and applies it to the element
//! the component puts in its parent.

use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Checkbox};

#[name(Id)]
enum Ids { Save, Done, Menu, Other }

#[name(Group)]
enum Card { Row }

#[test]
fn a_component_takes_a_state_condition() {
    let mut app = Harness::rx(400.0, 200.0, |_| {
        column().p_4().child(Button::new(Text::untranslated("Save")).id(Ids::Save).when(State::Hover, |s| s.opacity(0.5))).into()
    });
    assert_eq!(app.computed_style(Ids::Save).opacity, 1.0);
    app.hover(Ids::Save);
    assert_eq!(app.computed_style(Ids::Save).opacity, 0.5);
}

#[test]
fn a_component_follows_its_groups_focus() {
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let done = cx.input(false);
        let shown = State::group(Card::Row, State::Hover) | State::group(Card::Row, State::FocusWithin);
        column().p_4().gap_2()
            .child(row().group(Card::Row).gap_2()
                .child(Checkbox::new(done).accessibility_label(Text::untranslated("Done")).id(Ids::Done))
                .child(Button::new(Text::untranslated("More")).id(Ids::Menu).opacity(0.0).when(shown, |s| s.opacity(1.0))))
            .child(Button::new(Text::untranslated("Other")).id(Ids::Other))
            .into()
    });
    assert_eq!(app.computed_style(Ids::Menu).opacity, 0.0);
    app.click(Ids::Done);
    assert_eq!(app.computed_style(Ids::Menu).opacity, 1.0, "focus inside the row shows it");
    app.press(Key::Tab);
    assert!(app.is_focused(Ids::Menu), "Tab reaches it");
    app.press(Key::Tab);
    assert!(app.is_focused(Ids::Other));
    app.hover(Ids::Other);
    assert_eq!(app.computed_style(Ids::Menu).opacity, 0.0, "focus and pointer outside hide it");
}

#[test]
fn a_bool_applies_now() {
    let app = Harness::rx(400.0, 200.0, |_| {
        column().p_4()
            .child(Button::new(Text::untranslated("Save")).id(Ids::Save).when(true, |s| s.opacity(0.25)))
            .child(Button::new(Text::untranslated("Other")).id(Ids::Other).when(false, |s| s.opacity(0.25)))
            .into()
    });
    assert_eq!(app.computed_style(Ids::Save).opacity, 0.25);
    assert_eq!(app.computed_style(Ids::Other).opacity, 1.0);
}
