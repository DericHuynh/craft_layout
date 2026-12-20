//! `cx.retain` over a collection, an alert dialog's outcome (`()` closes,
//! `false` stays, `Err(message)` stays and says why), and
//! `Harness::focus` without a pointer.

use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::components::{AlertDialog, Button, Checkbox};

#[name(Id)]
enum Ids { Open, Count, Check, Other }

fn app(fails: bool) -> Harness {
    Harness::rx(500.0, 400.0, move |cx| {
        let tasks = cx.keyed::<u32, bool>();
        for (id, done) in [(1, true), (2, false), (3, true)] { cx.insert(tasks, id, done); }
        let confirm = cx.input(false);
        let tries = cx.input(0u32);
        column()
            .child(Button::new(Text::untranslated("clear")).id(Ids::Open).on_click(move |cx| cx[confirm] = true))
            .child(text(move |cx| Text::data(format!("{}", cx.iter(tasks).count()))).id(Ids::Count))
            .child(AlertDialog::new(confirm).title(Text::untranslated("Remove?")).on_ok(move |cx| -> Result<(), Text> {
                cx[tries] += 1;
                if fails && cx[tries] == 1 { return Err(Text::untranslated("Busy, try again")); }
                let gone = cx.retain(tasks, |_, done| !*done);
                assert_eq!(gone, 2);
                Ok(())
            }))
            .into()
    })
}

#[test]
fn retain_removes_what_it_refuses_and_unit_closes() {
    let mut app = app(false);
    assert_eq!(app.text(Ids::Count), "3");
    app.click(Ids::Open);
    app.click(Role::Button.named(craft_ui::strings::KitMessage::Ok));
    assert_eq!(app.text(Ids::Count), "1");
    assert!(!app.exists(Role::AlertDialog.labeled("Remove?")), "closed");
}

#[test]
fn an_error_keeps_it_open_and_says_why() {
    let mut app = app(true);
    app.click(Ids::Open);
    app.click(Role::Button.named(craft_ui::strings::KitMessage::Ok));
    assert!(app.exists(Role::AlertDialog.labeled("Remove?")), "still open");
    assert!(app.exists(Role::Alert.labeled("Busy, try again")), "the message, read out");
    assert_eq!(app.text(Ids::Count), "3");
    app.click(Role::Button.named(craft_ui::strings::KitMessage::Ok));
    assert!(!app.exists(Role::AlertDialog.labeled("Remove?")));
    assert_eq!(app.text(Ids::Count), "1");
    app.click(Ids::Open);
    assert!(!app.exists(Role::Alert.labeled("Busy, try again")), "a new question starts clean");
}

#[test]
fn focus_without_a_pointer() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let on = cx.input(false);
        column()
            .child(Checkbox::new(on).accessibility_label(Text::untranslated("A")).id(Ids::Check))
            .child(Button::new(Text::untranslated("other")).id(Ids::Other))
            .into()
    });
    app.focus(Ids::Check);
    assert!(app.is_focused(Ids::Check));
    app.press(Key::Space);
    assert!(app.accessibility().iter().any(|n| n.role == Role::Checkbox && n.checked == Some(true)), "keys go to it");
    app.focus(Ids::Other);
    assert!(app.is_focused(Ids::Other));
}

#[test]
fn application_focus_requests_cannot_escape_a_modal() {
    use craft_ui::rx::components::Dialog;
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let open = cx.input(false);
        let outside = cx.node_ref();
        column()
            .child(div().role(Role::Button).focusable().aria_label(Text::untranslated("outside")).node_ref(outside))
            .child(Button::new(Text::untranslated("open")).on_click(move |cx| cx[open] = true))
            .child(Dialog::new(open).title(Text::untranslated("Scope")).content(move |_| {
                Button::new(Text::untranslated("try to escape")).on_click(move |cx| {
                    if let Some(el) = cx[outside] { el.focus(); }
                }).into()
            })).into()
    });
    app.click("open");
    app.click("try to escape");
    assert!(app.is_focused(Role::Button.labeled("try to escape")));
    app.press(Key::Escape);
    assert!(app.is_focused(Role::Button.labeled("open")));
}

#[test]
fn focused_child_can_disappear_without_escaping_the_modal() {
    use craft_ui::rx::components::Dialog;
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let open = cx.input(false);
        column()
            .child(Button::new(Text::untranslated("open")).on_click(move |cx| cx[open] = true))
            .child(Dialog::new(open).title(Text::untranslated("Scope")).content(move |cx| {
                let visible = cx.input(true);
                column()
                    .child(show(move |cx| cx[visible]).then(move |_| Button::new(Text::untranslated("remove me")).on_click(move |cx| cx[visible] = false).into()))
                    .child(Button::new(Text::untranslated("remaining"))).into()
            })).into()
    });
    app.click("open");
    app.click("remove me");
    assert!(!app.exists(Role::Button.labeled("remove me")));
    assert!(app.is_focused(Role::Button.labeled("Close")) || app.is_focused(Role::Button.labeled("remaining")), "focus stays within the modal");
    app.press(Key::Escape);
    assert!(app.is_focused(Role::Button.labeled("open")));
}
