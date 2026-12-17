//! Actions and the keymap (`docs/history/STYLING.md` §4.8): shortcuts run actions, menus
//! show what the keymap binds, and the kit's own keys can be rebound.

use craft_ui::rx::components::{Button, Dialog, DropdownMenu};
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
impl Names<kind::Id> for Ids {}

/// A page that renames on `Edit::Rename`, with a menu offering it.
fn page(log: Rc<RefCell<Vec<&'static str>>>) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> {
    move |_| {
        column()
            .on(Edit::Rename, move |_, _| log.borrow_mut().push("rename"))
            .child(Button::new(Text::untranslated("Field")).id(Ids::Field))
            .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("Actions"))).menu(|menu| menu.action_item(Text::untranslated("Rename"), Edit::Rename)))
            .into()
    }
}

// Phase B gate: F2 runs Rename.
#[test]
fn f2_runs_rename_and_the_menu_shows_f2() {
    keymap::reset();
    keymap::bind(shortcut!("f2"), Edit::Rename);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = Harness::rx(400.0, 300.0, page(log.clone()));
    app.click(Ids::Field);
    app.press(Key::F(2));
    assert_eq!(*log.borrow(), ["rename"], "the key runs the action from the focused element up");
    app.click("Actions");
    assert!(app.exists("F2"), "the menu shows the bound key, read from the keymap");
    app.click("Rename");
    assert_eq!(*log.borrow(), ["rename", "rename"], "choosing the item runs the same action");
    keymap::reset();
}

/// Keys bound on an element apply while focus is inside it, ahead of the
/// app's keymap; the nearest binding wins, and outside, the app's applies.
#[test]
fn a_subtree_binds_its_own_keys() {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Panel { Save, Run }
    impl Action for Panel {}
    keymap::reset();
    keymap::bind(shortcut!("f5"), Edit::Rename);
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| {
        let (a, b, c) = (l.clone(), l.clone(), l.clone());
        column()
            .on(Edit::Rename, move |_, _| a.borrow_mut().push("rename"))
            .on(Panel::Save, move |_, _| b.borrow_mut().push("save"))
            .on(Panel::Run, move |_, _| c.borrow_mut().push("run"))
            .child(column().shortcut(shortcut!("f5"), Panel::Save).child(Button::new(Text::untranslated("Editor")))
                .child(column().shortcut(shortcut!("f5"), Panel::Run).child(Button::new(Text::untranslated("Console")))))
            .child(Button::new(Text::untranslated("Outside")))
            .into()
    });
    app.click("Editor");
    app.press(Key::F(5));
    app.click("Console");
    app.press(Key::F(5));
    app.click("Outside");
    app.press(Key::F(5));
    assert_eq!(*log.borrow(), ["save", "run", "rename"]);
    keymap::reset();
}

/// An action declared once: its words name the button and the menu item
/// made from it, and while it is unavailable they are disabled and its
/// key does nothing.
#[test]
fn an_action_names_and_disables_every_way_in() {
    use craft_ui::rx::NamedAction;
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Doc { Save }
    impl Action for Doc {}
    impl NamedAction for Doc {
        fn label(&self) -> Text { Text::untranslated("Save") }
    }
    keymap::reset();
    keymap::bind(shortcut!("f9"), Doc::Save);
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let mut app = Harness::rx(400.0, 300.0, move |cx| {
        let dirty = cx.input(false);
        cx.enable(Doc::Save, move |cx| cx[dirty]);
        let l = l.clone();
        column()
            .on(Doc::Save, move |_, _| l.borrow_mut().push("save"))
            .children((
                Button::of(Doc::Save).id(Ids::Field),
                Button::new(Text::untranslated("Edit")).on_click(move |cx| cx[dirty] = true),
                DropdownMenu::new().trigger(Button::new(Text::untranslated("File"))).menu(|menu| menu.action_of(Doc::Save)),
            ))
            .into()
    });
    let disabled = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::Button && n.name == "Save").map(|n| n.disabled);
    assert_eq!(disabled(&app), Some(true), "named by the action, disabled while clean");
    app.click(Ids::Field);
    app.press(Key::F(9));
    assert!(log.borrow().is_empty(), "neither the button nor the key runs it");
    app.click("Edit");
    assert_eq!(disabled(&app), Some(false));
    app.click(Ids::Field);
    app.press(Key::F(9));
    app.click("File");
    app.click(Role::MenuItem.labeled("Save"));
    assert_eq!(*log.borrow(), ["save", "save", "save"], "button, key and menu item");
    keymap::reset();
}

/// A button runs an action as its key does: the nearest handler from the
/// button up, and an inner handler wins.
#[test]
fn a_button_runs_its_action_through_the_nearest_handler() {
    keymap::reset();
    let log = Rc::new(RefCell::new(Vec::new()));
    let (outer, inner) = (log.clone(), log.clone());
    let mut app = Harness::rx(400.0, 300.0, move |_| column()
        .on(Edit::Rename, move |_, _| outer.borrow_mut().push("outer"))
        .child(Button::new(Text::untranslated("Rename")).action(Edit::Rename))
        .child(column().on(Edit::Rename, move |_, _| inner.borrow_mut().push("inner")).child(Button::new(Text::untranslated("Inner")).action(Edit::Rename)))
        .into());
    app.click("Rename");
    app.click("Inner");
    assert_eq!(*log.borrow(), ["outer", "inner"]);
}

#[test]
fn an_unbound_action_shows_no_key_and_a_rebound_one_shows_its_new_key() {
    keymap::reset();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = Harness::rx(400.0, 300.0, page(log.clone()));
    app.click("Actions");
    assert!(!app.exists("F2"));
    app.press(Key::Escape);
    keymap::rebind(Edit::Rename, [shortcut!("mod-r")]);
    let mut app = Harness::rx(400.0, 300.0, page(log.clone()));
    app.click("Actions");
    // The primary modifier shows as this OS has it: ⌘ on macOS, Ctrl elsewhere.
    let key = if craft_ui::platform::primary_is_command() { "⌘R" } else { "Ctrl+R" };
    assert!(app.exists(key), "the primary modifier shows as {key}");
    keymap::reset();
}

#[test]
fn with_nothing_focused_an_action_runs_from_the_windows_content() {
    keymap::reset();
    keymap::bind(shortcut!("f2"), Edit::Rename);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = Harness::rx(400.0, 300.0, page(log.clone()));
    app.press(Key::F(2));
    assert_eq!(*log.borrow(), ["rename"]);
    keymap::reset();
}

// Phase B gate: rebinding `KitAction::Dismiss` changes what closes a dialog.
#[test]
fn rebinding_dismiss_changes_what_closes_a_dialog() {
    keymap::reset();
    let mut app = Harness::rx(600.0, 400.0, |cx| {
        let open = cx.input(true);
        Dialog::new(open).title(Text::untranslated("Edit")).content(|_| column().child(Text::untranslated("Body")).into()).into()
    });
    keymap::rebind(KitAction::Dismiss, [shortcut!("q")]);
    app.press(Key::Escape);
    assert!(app.exists("Body"), "Escape no longer dismisses");
    app.press(Key::Char('q'));
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    assert!(!app.exists("Body"), "q does");
    keymap::reset();
}

#[test]
fn rebinding_the_arrows_moves_through_a_menu() {
    keymap::reset();
    keymap::rebind(KitAction::Down, [shortcut!("j")]);
    let mut app = Harness::rx(400.0, 300.0, |_| {
        DropdownMenu::new()
            .trigger(Button::new(Text::untranslated("Open")))
            .menu(|menu| menu.item(Text::untranslated("One"), |_| {}).item(Text::untranslated("Two"), |_| {}))
            .into()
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

/// A keymap file's context section, by action name: the subtree that is
/// the context binds its keys (`Element::keymap`), and the shortcut shown
/// for an action comes from the context's section ahead of the app's
/// keymap (`ContextKeymap::shortcut_for`, `shortcut_named`), so a menu
/// item shows the key that runs it there (`MenuItem::shortcut`).
#[test]
fn a_context_section_binds_its_subtree_and_names_its_shortcuts() {
    use craft_ui::keymap::{KeymapFile, KeymapSection};
    use craft_ui::rx::components::MenuItem;
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Doc { Save, Close }
    impl Action for Doc {}
    keymap::reset();
    keymap::register("Save", Doc::Save);
    keymap::register("Close", Doc::Close);
    let mut file = KeymapFile::new();
    file.add(KeymapSection::new([("f4", "Save"), ("f8", "Close")]));
    file.add(KeymapSection::with_context("Editor", [("f6", "Save")]));
    keymap::load(&file).unwrap();
    let editor = file.context(Some("Editor")).unwrap();
    assert_eq!(editor.name(), Some("Editor"));
    assert_eq!(editor.shortcut_for(Doc::Save), Some(shortcut!("f6")), "the context's own binding");
    assert_eq!(editor.shortcut_named("Save"), Some(shortcut!("f6")), "found by the action's name");
    assert_eq!(editor.shortcut_named("Close"), Some(shortcut!("f8")), "else the app's keymap's");
    assert_eq!(keymap::shortcut_named("Save"), Some(shortcut!("f4")), "outside the context, the app's");
    assert_eq!(editor.shortcut_named("Nothing"), None);
    let mut broken = KeymapFile::new();
    broken.add(KeymapSection::with_context("Editor", [("f6", "Nothing")]));
    assert!(broken.context(Some("Editor")).is_err(), "an unknown name is an error, as loading gives");

    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| {
        let a = l.clone();
        let keys = file.context(Some("Editor")).unwrap();
        let hint = keys.shortcut_for(Doc::Save);
        column()
            .on(Doc::Save, move |_, _| a.borrow_mut().push("save"))
            .child(column().keymap(&keys).child(Button::new(Text::untranslated("Editor")))
                .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("File")))
                    .menu(move |menu| menu.entry(MenuItem::new(Text::untranslated("Save")).shortcut(hint)))))
            .child(Button::new(Text::untranslated("Outside")))
            .into()
    });
    app.click("Editor");
    app.press(Key::F(6));
    app.click("Outside");
    app.press(Key::F(6));
    app.press(Key::F(4));
    assert_eq!(*log.borrow(), ["save", "save"], "F6 saves inside the context only; F4 everywhere");
    app.click("File");
    assert!(app.exists("F6"), "the menu shows the context's key");
    keymap::reset();
}
