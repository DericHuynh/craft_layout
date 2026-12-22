//! The same action is reachable from assistive technology, buttons, menus,
//! the command palette and a keyboard. Fields link to their real controls.
use craft_ui::{
    a11y::{Role, State},
    components::IconName,
    keymap,
    prelude::*,
    rx::components::{
        Button, Checkbox, CommandPalette, Dialog, DropdownMenu, Field, IconButton, MenuItem,
        TextInput,
    },
};
use std::{cell::Cell, rc::Rc};

#[messages]
enum Msg {
    #[text("Rename")]
    Rename,
    #[text("More")]
    More,
    #[text("Palette")]
    Palette,
    #[text("Name")]
    Name,
    #[text("Full name")]
    Hint,
    #[text("This field is required")]
    Error,
    #[text("Subscribe")]
    Subscribe,
}

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Edit {
    #[action(label = Msg::Rename, icon = IconName::Pencil, shortcut = "f2")]
    Rename,
}

#[name(Id)]
enum Ids {
    Rename,
    Field,
    Open,
    First,
    Preferred,
}

#[test]
fn command_metadata_and_dispatch_are_shared() {
    keymap::reset();
    let calls = Rc::new(Cell::new(0));
    let observed = calls.clone();
    let mut app = Harness::rx(760., 560., move |cx| {
        let open = cx.input(false);
        let edit = action(cx, Edit::Rename)
            .requires(|_| Decision::Allowed)
            .run(move |_| observed.set(observed.get() + 1));
        column()
            .child(IconButton::new(edit).id(Ids::Rename))
            .child(Button::new(Msg::Palette).on_click(move |cx| cx[open] = true))
            .child(
                DropdownMenu::new()
                    .trigger(Button::new(Msg::More))
                    .menu(move |menu| menu.entry(MenuItem::action(edit))),
            )
            .child(CommandPalette::new(open).action(edit))
            .into()
    });
    assert!(app.exists(Role::Button.named(Msg::Rename)));
    assert_eq!(
        keymap::shortcut_for(Edit::Rename),
        Some(craft_ui::shortcut!("f2"))
    );
    app.click(Ids::Rename).press(Key::F(2));
    assert_eq!(calls.get(), 2);
    app.click("More").click(Role::MenuItem.named(Msg::Rename));
    assert_eq!(calls.get(), 3);
    app.click("Palette").press(Key::Enter);
    assert_eq!(calls.get(), 4);
    keymap::rebind(Edit::Rename, [craft_ui::shortcut!("f7")]);
    let _ = Button::of(Edit::Rename);
    app.press(Key::F(2)).press(Key::F(7));
    assert_eq!(calls.get(), 5);
    keymap::unbind(craft_ui::shortcut!("f7"));
    let _ = MenuItem::action(Edit::Rename);
    assert_eq!(keymap::shortcut_for(Edit::Rename), None);
    keymap::reset();
}

#[test]
fn field_control_owns_validation_references_and_label_focus() {
    let mut app = Harness::rx(480., 300., |cx| {
        let name = cx.input(String::new());
        let error = cx.derive(move |cx| cx[name].is_empty().then(|| Text::from(Msg::Error)));
        column()
            .child(
                Field::labelled(Msg::Name)
                    .control(TextInput::new(name).id(Ids::Field))
                    .description(Msg::Hint)
                    .error_from(error)
                    .required(),
            )
            .child(Field::labelled(Msg::Subscribe).control(Checkbox::new(false)))
            .into()
    });
    let field = |app: &Harness| {
        app.accessibility()
            .into_iter()
            .find(|n| n.role == Role::TextInput)
            .unwrap()
    };
    let input = field(&app);
    assert_eq!(input.name, "Name");
    assert!(input.invalid && input.required);
    assert!(input.described_by.is_some() && input.also_described_by.is_some());
    assert_eq!(input.description, "Full name This field is required");
    app.click("Name");
    assert!(app.is_focused(Ids::Field));
    app.type_text("Ada");
    let input = field(&app);
    assert!(!input.invalid && input.also_described_by.is_none());
    assert_eq!(input.description, "Full name");
    app.click("Subscribe");
    assert!(app.is_focused(Role::Checkbox.named(Msg::Subscribe)));
}

#[test]
fn dialog_initial_focus_is_scoped_and_falls_back_if_disabled() {
    for disabled in [false, true] {
        let mut app = Harness::rx(720., 560., move |cx| {
            let open = cx.input(false);
            column()
                .child(
                    Button::new(Msg::More)
                        .id(Ids::Open)
                        .on_click(move |cx| cx[open] = true),
                )
                .child(
                    Dialog::new(open)
                        .title(Msg::Name)
                        .initial_focus(Ids::Preferred)
                        .restore_focus()
                        .content_element(move |_| {
                            column().child(Button::new(Msg::More).id(Ids::First)).child(
                                Button::new(Msg::Rename)
                                    .id(Ids::Preferred)
                                    .disabled(move |_| disabled),
                            )
                        }),
                )
                .into()
        });
        for _ in 0..2 {
            app.click(Ids::Open).advance(500.);
            let target = if disabled { Ids::First } else { Ids::Preferred };
            assert_eq!(app.in_state(target, State::Focus), Some(true));
            app.press(Key::Escape).advance(500.);
            assert!(app.is_focused(Ids::Open));
        }
    }
}

#[test]
fn custom_content_retains_button_semantics_and_audit_guidance() {
    let calls = Rc::new(Cell::new(0));
    let observed = calls.clone();
    let mut app = Harness::rx(480., 300., move |_| {
        column()
            .child(
                Button::custom(Msg::Rename, div())
                    .on_click(move |_| observed.set(observed.get() + 1)),
            )
            .child(Button::blank())
            .into()
    });
    app.press(Key::Tab).press(Key::Enter);
    assert!(app.is_focused(Role::Button.named(Msg::Rename)));
    assert_eq!(calls.get(), 1);
    let reports = app.accessibility_diagnostics();
    assert_eq!(
        reports
            .iter()
            .filter(|s| s.contains("button-name") && s.contains("Button::custom"))
            .count(),
        1
    );
}
