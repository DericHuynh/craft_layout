//! A row binds its entry's fields: `cx.cells(entry)` gives each field as
//! a cell, a control takes the field itself, `.on_change` hears the
//! user's changes, and a control's name follows a rule.

use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Checkbox, Select, Slider, Switch};
use craft_ui::rx::{EntryRow, Model};

#[name(Id)]
enum Ids { Check(u32), Rename, Done, Heard, Pick, Level }

#[derive(Model, Clone, PartialEq, Debug)]
struct Task { title: String, done: bool }

fn app() -> Harness {
    Harness::rx(400.0, 300.0, |cx| {
        let tasks = cx.keyed::<u32, Task>();
        cx.insert(tasks, 1, Task { title: "Write".into(), done: false });
        let heard = cx.input(Vec::<String>::new());
        let pick = cx.input(Some(1u32));
        let level = cx.input(0.5f32);
        column()
            .child(for_each_in(tasks).row(move |EntryRow { cx, item, .. }| {
                let id = *item.key();
                let t = cx.cells(item);
                Checkbox::new(t.done)
                    .accessibility_label_with(move |cx| Text::data(format!("Mark {} done", cx[t.title])))
                    .on_change(move |cx, &done| { let said = format!("{} {done}", cx[t.title]); cx[heard].push(said) })
                    .id(Ids::Check(id))
                    .into()
            }))
            .child(Button::new(Text::untranslated("rename")).id(Ids::Rename).on_click(move |cx| cx[&tasks.entry(1)].title = "Edit".into()))
            .child(Button::new(Text::untranslated("done")).id(Ids::Done).on_click(move |cx| cx[&tasks.entry(1)].done = true))
            .child(text(move |cx| Text::data(cx[heard].join(","))).id(Ids::Heard))
            .child(Select::labeled(pick, |_, n: &u32| Text::data(format!("{n}"))).items([1, 2]).id(Ids::Pick)
                .on_change(move |cx, v: &Option<u32>| cx[heard].push(format!("pick {v:?}"))))
            .child(Slider::new(level).id(Ids::Level).on_change(move |cx, _: &f32| cx[heard].push("level".into())))
            .child(Switch::new(cx.input(false)).accessibility_label_with(|_| Text::untranslated("Dark")))
            .into()
    })
}

#[test]
fn a_control_takes_a_field_and_hears_only_the_user() {
    let mut app = app();
    app.click(Ids::Check(1));
    assert_eq!(app.text(Ids::Heard), "Write true");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Checkbox && n.checked == Some(true)), "the field changed");
    app.click(Ids::Check(1));
    assert_eq!(app.text(Ids::Heard), "Write true,Write false");
    app.click(Ids::Done);
    assert_eq!(app.text(Ids::Heard), "Write true,Write false", "the app's own write is not a change");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Checkbox && n.checked == Some(true)), "but it shows");
}

#[test]
fn a_name_follows_its_rule() {
    let mut app = app();
    assert!(app.exists(Role::Checkbox.labeled("Mark Write done")));
    app.click(Ids::Rename);
    assert!(app.exists(Role::Checkbox.labeled("Mark Edit done")), "renamed with its task");
    assert!(app.exists(Role::Switch.labeled("Dark")));
}

#[test]
fn select_and_slider_report_changes() {
    let mut app = app();
    app.click(Ids::Pick);
    app.click(Role::Option.labeled("2"));
    assert_eq!(app.text(Ids::Heard), "pick Some(2)");
    app.click(Ids::Level);
    assert!(app.text(Ids::Heard).ends_with("level"));
}
