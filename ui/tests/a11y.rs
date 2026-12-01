//! The accessibility tree assistive technology sees through the web host.

use craft_ui::a11y::Role;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Docs,
    Prev,
    Del,
    Menu,
    Open,
    After,
    Save,
    Close,
    Elsewhere,
}

impl craft_ui::name::IdKey for Ids {}


#[test]
fn the_tree_names_roles_and_follows_focus() {
    let mut web = WebApp::new(400.0, 300.0, |cx| {
        let count = cx.signal(0);
        column()
            .child(column().role(Role::Heading(1)).child("Settings"))
            .child(column().child("Plain words"))
            .child(button().id(Ids::Save).w_16().h_8().on_click(move |_| count.set_with(|c| c + 1)).child("Save"))
            .child(button().id(Ids::Close).size_8().aria_label("Close").child("×"))
            .child(Link::new().id(Ids::Docs).href(craft_ui::url::Url::from_static("https://example.com")).child("Docs"))
            .child(text(move || format!("saved {}", count.get())))
            .into_view()
    });
    web.frame(0.0);
    let tree = web.harness().accessibility();
    let find = |role: Role, name: &str| tree.iter().find(|n| n.role == role && n.name == name).unwrap_or_else(|| panic!("no {role:?} {name:?} in {tree:#?}")).clone();
    find(Role::Heading(1), "Settings");
    find(Role::Text, "Plain words");
    let save = find(Role::Button, "Save");
    find(Role::Button, "Close");
    let docs = find(Role::Link, "Docs");
    assert_eq!(docs.href.as_deref(), Some("https://example.com"));
    assert!(save.focusable && !save.focused && save.bounds.width > 0.0);
    assert!(!tree.iter().any(|n| n.role == Role::Text && n.name == "Save"), "a button's text is its name, not a separate node");
    let json = web.accessibility_json();
    assert!(json.contains("\"role\":\"heading\",\"level\":1") && json.contains("\"name\":\"Close\""), "{json}");
    // The JS mirror builds the DOM a screen reader reads from it.
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("a11y-tree.json");
    std::fs::write(&path, &json).unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/a11y_dom.mjs");
    match std::process::Command::new("node").arg(&script).arg(&path).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(error) => eprintln!("skipping the JS mirror check: no node ({error})"),
    }

    // Assistive technology activates and focuses through the tree.
    web.a11y_action(save.id, 0);
    assert!(web.harness().accessibility().iter().any(|n| n.role == Role::Text && n.name == "saved 1"));
    web.a11y_action(save.id, 1);
    assert!(web.harness().accessibility().iter().any(|n| n.id == save.id && n.focused));
}

#[test]
fn hidden_elements_are_not_exposed() {
    let (_root, ()) = root(|cx| {
        let shown = cx.signal(true);
        let app = Harness::mount(cx, 200.0, 100.0, column().child(show(move || shown.get(), |_| column().child("Secret").into_view())).into_view());
        assert!(app.accessibility().iter().any(|n| n.name == "Secret"));
        shown.set(false);
        assert!(!app.accessibility().iter().any(|n| n.name == "Secret"));
    });
}

#[test]
fn icon_only_buttons_have_names() {
    let mut web = WebApp::new(300.0, 200.0, |_| {
        column()
            .child(Button::new().id(Ids::Prev).icon(IconName::ChevronLeft))
            .child(Button::new().id(Ids::Del).icon(IconName::Close).tooltip("Remove item"))
            .into_view()
    });
    web.frame(0.0);
    let tree = web.harness().accessibility();
    let names: Vec<&str> = tree.iter().filter(|n| n.role == Role::Button).map(|n| n.name.as_str()).collect();
    assert!(names.contains(&"Chevron left"), "{names:?}");
    assert!(names.contains(&"Remove item"), "{names:?}");
}

/// A popover menu works from the keyboard alone: Tab reaches its trigger,
/// Enter opens it, Tab walks its items before leaving it, Enter chooses,
/// and focus returns to the trigger when it closes (as with Escape).
#[test]
fn a_popover_menu_works_from_the_keyboard() {
    let (_root, ()) = root(|cx| {
        let chosen = cx.signal("nothing");
        let view = row().items_center()
            .child(
                Popover::new().id(Ids::Menu).trigger(Button::new().id(Ids::Open).label("Actions")).content(move |_, state| {
                    column()
                        .children(["Rename", "Delete"].into_iter().map(move |label| {
                            button().child(label).on_click(move |_| {
                                chosen.set(label);
                                state.dismiss();
                            })
                        }))
                        .into_view()
                }),
            )
            .child(Button::new().id(Ids::After).label("After"))
            .into_view();
        let mut app = Harness::mount(cx, 400.0, 300.0, view);
        let focused = |app: &Harness| app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name);
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Actions"));
        app.press(Key::Enter);
        assert!(app.exists("Rename"), "Enter opens the menu");
        // Screen readers read the open menu where it belongs: under its
        // trigger, before what follows it on the page.
        let names: Vec<String> = app.accessibility().into_iter().filter(|node| node.focusable).map(|node| node.name).collect();
        assert_eq!(names, ["Actions", "Rename", "Delete", "After"], "the reading order");
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Rename"), "Tab goes into the open menu");
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("Delete"));
        app.press(Key::Enter);
        assert_eq!(chosen.get(), "Delete", "Enter chooses the item");
        assert!(!app.exists("Rename"), "choosing closes the menu");
        assert_eq!(focused(&app).as_deref(), Some("Actions"), "focus returns to the trigger");
        app.press(Key::Space);
        assert!(app.exists("Rename"), "Space opens it too");
        app.press(Key::Tab);
        app.press(Key::Escape);
        assert!(!app.exists("Rename"), "Escape closes it");
        assert_eq!(focused(&app).as_deref(), Some("Actions"), "and focus returns");
        app.press(Key::Tab);
        assert_eq!(focused(&app).as_deref(), Some("After"), "with the menu closed, Tab moves on");
    });
}

/// With the pointer: a press outside closes the menu, a press on its
/// trigger while it is open closes it without the same press reopening it,
/// and the next click opens it again.
#[test]
fn a_popover_menu_closes_on_outside_and_trigger_presses() {
    let mut app = Harness::new(400.0, 300.0, |_| {
        // The menu opens below its trigger; the other box is clear of it.
        row().items_center()
            .justify_between()
            .child(Popover::new().id(Ids::Menu).trigger(Button::new().id(Ids::Open).label("Actions")).content(|_, _| column().child("Rename").into_view()))
            .child(column().id(Ids::Elsewhere).size_16())
            .into_view()
    });
    app.click(Ids::Open);
    assert!(app.exists("Rename"));
    app.click(Ids::Elsewhere);
    assert!(!app.exists("Rename"), "an outside press closes it");
    app.click(Ids::Open);
    assert!(app.exists("Rename"));
    app.click(Ids::Open);
    assert!(!app.exists("Rename"), "a press on the trigger closes it, and does not reopen it");
    app.click(Ids::Open);
    assert!(app.exists("Rename"), "the next click opens it");
}
