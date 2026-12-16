//! The accessibility tree assistive technology sees through the web host.

use craft_ui::a11y::Role;
use craft_ui::components::IconName;
use craft_ui::rx::components::{Button, Link, Popover};
use craft_ui::prelude::*;
use craft_ui::rx;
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

impl Names<kind::Id> for Ids {}


#[test]
fn the_tree_names_roles_and_follows_focus() {
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let count = cx.input(0);
        column()
            .child(column().role(Role::Heading(1)).child(Text::untranslated("Settings")))
            .child(column().child(Text::untranslated("Plain words")))
            .child(rx::button().id(Ids::Save).w_16().h_8().on(Click, move |cx, _| cx[count] += 1).child(Text::untranslated("Save")))
            .child(rx::button().id(Ids::Close).size_8().aria_label(Text::untranslated("Close")).child(Text::untranslated("×")))
            .child(column().id(Ids::Docs).child(Link::new(Text::untranslated("Docs")).href(craft_ui::url::Url::from_static("https://example.com"))))
            .child(text(move |cx| Text::data(format!("saved {}", cx[count]))))
            // A region away from the origin, a button in it: the mirror
            // nests the button's element in the region's.
            .child(column().role(Role::Region).aria_label(Text::untranslated("Panel")).p_4().child(rx::button().w_16().h_8().child(Text::untranslated("Inner"))))
            .into()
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
    let update = craft_ui::a11y::Retained::new().update(tree.clone());
    std::fs::write(&path, format!("{{\"tree\":{json},\"update\":{}}}", update.to_json())).unwrap();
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
    let shown = HostCell::new(true);
    let s = shown.clone();
    let app = Harness::rx(200.0, 100.0, move |_| column().child(show(move |cx| s.get(cx)).then(|_| column().child(Text::untranslated("Secret")).into())).into());
    assert!(app.accessibility().iter().any(|n| n.name == "Secret"));
    shown.set(false);
    settle();
    assert!(!app.accessibility().iter().any(|n| n.name == "Secret"));
}

#[test]
fn icon_only_buttons_have_names() {
    let mut web = WebApp::rx(300.0, 200.0, |_| {
        column()
            .child(Button::new(Text::untranslated("")).id(Ids::Prev).icon(IconName::ChevronLeft))
            .child(Button::new(Text::untranslated("")).id(Ids::Del).icon(IconName::Close).tooltip(Text::untranslated("Remove item")))
            .into()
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
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let chosen = cx.input("nothing");
        let open = cx.input(false);
        row().items_center()
            .child(
                Popover::new().id(Ids::Menu).open(open).trigger(Button::new(Text::untranslated("Actions")).id(Ids::Open)).content(move |_| {
                    column()
                        .children(["Rename", "Delete"].into_iter().map(move |label| {
                            rx::button().child(Text::data(label)).on(Click, move |cx, _| {
                                cx[chosen] = label;
                                cx[open] = false;
                            })
                        }))
                        .into()
                }),
            )
            .child(Button::new(Text::untranslated("After")).id(Ids::After))
            .child(text(move |cx| Text::data(String::from(cx[chosen]))).id(Ids::Docs))
            .into()
    });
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
        assert_eq!(app.text(Ids::Docs), "Delete", "Enter chooses the item");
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
}

/// With the pointer: a press outside closes the menu, a press on its
/// trigger while it is open closes it without the same press reopening it,
/// and the next click opens it again.
#[test]
fn a_popover_menu_closes_on_outside_and_trigger_presses() {
    let mut app = Harness::rx(400.0, 300.0, |_| {
        // The menu opens below its trigger; the other box is clear of it.
        row().items_center()
            .justify_between()
            .child(Popover::new().id(Ids::Menu).trigger(Button::new(Text::untranslated("Actions")).id(Ids::Open)).content(|_| column().child(Text::untranslated("Rename")).into()))
            .child(column().id(Ids::Elsewhere).size_16())
            .into()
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

/// The ids of the retained-update test.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Retain {
    Count,
    List,
    Toggle,
}

impl Names<kind::Id> for Retain {}

#[test]
fn retained_updates_send_only_what_changed() {
    use craft_ui::a11y::Retained;
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let count = cx.input(0);
        let shown = cx.input(false);
        column()
            .child(rx::button().id(Retain::Count).w_16().h_8().on(Click, move |cx, _| cx[count] += 1).child(Text::untranslated("Add")))
            .child(rx::button().id(Retain::Toggle).w_16().h_8().on(Click, move |cx, _| cx[shown] = !cx[shown]).child(Text::untranslated("Toggle")))
            .child(text(move |cx| Text::data(format!("count {}", cx[count]))))
            .child(show(move |cx| cx[shown]).then(|_| column().role(Role::Region).aria_label(Text::untranslated("More")).child(Text::untranslated("Shown")).into()))
            .child(column().id(Retain::List).h(px(100.0)).overflow_y_scroll().children((0..20).map(|i| rx::button().h(px(20.0)).child(Text::data(format!("row {i}"))))))
            .into()
    });
    web.frame(0.0);
    let mut retained = Retained::new();
    // Each step: the update, the whole tree after it, and the update a new
    // mirror would get, for the JS check below.
    let mut steps = Vec::new();
    let mut step = |web: &mut WebApp, retained: &mut Retained| {
        let tree = web.harness().accessibility();
        let update = retained.update(tree.clone());
        let fresh = Retained::new().update(tree.clone());
        steps.push(format!("{{\"update\":{},\"tree\":{},\"fresh\":{}}}", update.to_json(), craft_ui::a11y::to_json(&tree), fresh.to_json()));
        (tree, update)
    };
    let (tree, first) = step(&mut web, &mut retained);
    assert_eq!(first.nodes.len(), tree.len(), "the first update carries the whole tree");
    assert!(first.root.as_ref().is_some_and(|root| !root.is_empty()));
    let (_, again) = step(&mut web, &mut retained);
    assert!(again.is_empty(), "nothing changed: {again:?}");

    // A click changes one text: only it is sent.
    let add = tree.iter().find(|n| n.name == "Add").unwrap().id;
    web.a11y_action(add, 0);
    web.frame(16.0);
    let (_, click) = step(&mut web, &mut retained);
    let names: Vec<_> = click.nodes.iter().map(|n| n.node.name.as_str()).collect();
    assert_eq!(names, ["count 1"], "{click:?}");

    // A scroll moves twenty rows on the canvas; the update is the scroll
    // container's offset alone.
    let list = tree.iter().find(|n| n.scroll.is_some()).unwrap().clone();
    web.wheel(list.bounds.x + 10.0, list.bounds.y + 10.0, 0.0, 30.0, Modifiers::default());
    web.frame(32.0);
    let (_, scroll) = step(&mut web, &mut retained);
    assert_eq!(scroll.nodes.len(), 1, "{scroll:?}");
    assert_eq!(scroll.nodes[0].node.id, list.id);
    assert!(scroll.nodes[0].node.scroll.is_some_and(|(_, y)| y > 0.0));

    // A region appears: it, its text and the new top-level order; then it
    // goes and is removed.
    let toggle = tree.iter().find(|n| n.name == "Toggle").unwrap().id;
    web.a11y_action(toggle, 0);
    web.frame(48.0);
    let (_, shown) = step(&mut web, &mut retained);
    assert!(shown.root.is_some() && shown.nodes.iter().any(|n| n.node.name == "More"), "{shown:?}");
    let region = shown.nodes.iter().find(|n| n.node.name == "More").unwrap().node.id;
    web.a11y_action(toggle, 0);
    web.frame(64.0);
    let (_, hidden) = step(&mut web, &mut retained);
    assert!(hidden.removed.contains(&region), "{hidden:?}");

    // Focus moves: the two nodes whose focus changed.
    web.a11y_action(add, 1);
    web.frame(80.0);
    let (_, focus) = step(&mut web, &mut retained);
    assert_eq!(focus.focus, Some(add));

    // The JS mirror applies the updates in turn and ends where a fresh
    // mirror of each tree would be.
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("a11y-updates.json");
    std::fs::write(&path, format!("[{}]", steps.join(","))).unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/a11y_update.mjs");
    match std::process::Command::new("node").arg(&script).arg(&path).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(error) => eprintln!("skipping the JS mirror check: no node ({error})"),
    }
}
