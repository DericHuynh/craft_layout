//! Actions and the keymap (`STYLING.md` §4.8): shortcuts run actions, menus
//! show what the keymap binds, and the kit's own keys can be rebound.

use craft_ui::components::{Button, Dialog, DropdownMenu, MenuItem};
use craft_ui::keymap::{self, KitAction};
use craft_ui::prelude::*;
use craft_ui::shortcut;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Edit {
    Rename,
}
impl Action for Edit {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Field,
}
impl IdKey for Ids {}

/// A page that renames on `Edit::Rename`, with a menu offering it.
fn page(log: Rc<RefCell<Vec<&'static str>>>) -> impl for<'a> FnOnce(Cx<'a>) -> View<'a> {
    move |_| {
        column()
            .on_action(Edit::Rename, move || log.borrow_mut().push("rename"))
            .child(Button::new().id(Ids::Field).label("Field"))
            .child(DropdownMenu::new().trigger(Button::new().label("Actions")).menu(|menu| menu.item(MenuItem::new("Rename").action(Edit::Rename))))
            .into_view()
    }
}

// Phase B gate: F2 runs Rename.
#[test]
fn f2_runs_rename_and_the_menu_shows_f2() {
    keymap::reset();
    keymap::bind(shortcut!("f2"), Edit::Rename);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = Harness::new(400.0, 300.0, page(log.clone()));
    app.click(Ids::Field);
    app.press(Key::F(2));
    assert_eq!(*log.borrow(), ["rename"], "the key runs the action from the focused element up");
    app.click("Actions");
    assert!(app.exists("F2"), "the menu shows the bound key, read from the keymap");
    app.click("Rename");
    assert_eq!(*log.borrow(), ["rename", "rename"], "choosing the item runs the same action");
    keymap::reset();
}

#[test]
fn an_unbound_action_shows_no_key_and_a_rebound_one_shows_its_new_key() {
    keymap::reset();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = Harness::new(400.0, 300.0, page(log.clone()));
    app.click("Actions");
    assert!(!app.exists("F2"));
    app.press(Key::Escape);
    keymap::rebind(Edit::Rename, [shortcut!("mod-r")]);
    let mut app = Harness::new(400.0, 300.0, page(log.clone()));
    app.click("Actions");
    assert!(app.exists("⌘R"), "the primary modifier shows as ⌘ by default");
    keymap::reset();
}

#[test]
fn with_nothing_focused_an_action_runs_from_the_windows_content() {
    keymap::reset();
    keymap::bind(shortcut!("f2"), Edit::Rename);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = Harness::new(400.0, 300.0, page(log.clone()));
    app.press(Key::F(2));
    assert_eq!(*log.borrow(), ["rename"]);
    keymap::reset();
}

// Phase B gate: rebinding `KitAction::Dismiss` changes what closes a dialog.
#[test]
fn rebinding_dismiss_changes_what_closes_a_dialog() {
    keymap::reset();
    let (_root, ()) = root(|cx| {
        let open = cx.signal(true);
        let mut app = Harness::mount(cx, 600.0, 400.0, Dialog::new(open).title("Edit").content(|_| column().child("Body").into_view()).into_view());
        keymap::rebind(KitAction::Dismiss, [shortcut!("q")]);
        app.press(Key::Escape);
        assert!(open.get(), "Escape no longer dismisses");
        app.press(Key::Char('q'));
        assert!(!open.get(), "q does");
    });
    keymap::reset();
}

#[test]
fn rebinding_the_arrows_moves_through_a_menu() {
    keymap::reset();
    keymap::rebind(KitAction::Down, [shortcut!("j")]);
    let mut app = Harness::new(400.0, 300.0, |_| {
        DropdownMenu::new()
            .trigger(Button::new().label("Open"))
            .menu(|menu| menu.item(MenuItem::new("One")).item(MenuItem::new("Two")))
            .into_view()
    });
    app.click("Open");
    let focused = |app: &Harness| app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name);
    assert_eq!(focused(&app).as_deref(), Some("One"), "opening focuses the first item");
    app.press(Key::Down);
    assert_eq!(focused(&app).as_deref(), Some("One"), "Down is no longer bound");
    app.press(Key::Char('j'));
    assert_eq!(focused(&app).as_deref(), Some("Two"), "j moves down, as Down did");
    keymap::reset();
}
