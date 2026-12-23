use craft_ui::{
    app::Harness,
    input::{Host, Input},
    prelude::*,
    rx::{self, components::{Button, DropZone, Listbox, Table, Tree, TreeItem}, drag::DragAndDrop},
    script::Check,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
enum Ids { Other }

impl Names<kind::Id> for Ids {}

fn send(app: &mut Harness, input: &str) {
    app.send(Input::parse(input).unwrap()).unwrap();
}
fn focus(app: &Harness) -> String {
    app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).unwrap_or_default()
}
fn named(app: &Harness, name: &str) -> bool {
    app.accessibility().into_iter().any(|n| n.name == name)
}
fn t(text: &'static str) -> rx::Text { rx::Text::untranslated(text) }

#[test]
fn accessibility_controls_expose_only_the_drag_and_follow_focus() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let received = log.clone();
    let mut app = Harness::rx(580.0, 480.0, move |_| rx::column()
        .child(Listbox::labeled(|_, _: &u8| t("Source")).items([0]).drag_and_drop(DragAndDrop::new().draggable(|_, _| true)))
        .child(DropZone::new(t("Primary")).on_drop(|_, _| panic!("wrong target")))
        .child(DropZone::new(t("Backup")).on_drop(move |_, e| received.borrow_mut().push(e.items.texts.clone())))
        .child(Button::new(t("Other")).id(Ids::Other))
        .into());
    assert!(named(&app, "Other"));
    send(&mut app, "a11y-activate:@Source");
    assert_eq!(focus(&app), "Source");
    Check::announced("Started dragging.").holds(&app).unwrap();
    let nodes = app.accessibility();
    let announced = nodes.iter().find(|node| node.name.starts_with("Started dragging."));
    assert!(announced.and_then(|node| node.parent)
        .is_some_and(|parent| nodes.iter().any(|node| node.id == parent && node.live)),
        "the accessibility projection includes the changing text in its live region");
    assert!(!named(&app, "Other"));
    send(&mut app, "a11y-focus:#Ids::Other");
    send(&mut app, "blur");
    assert_eq!(focus(&app), "Source");
    send(&mut app, "a11y-focus:@Primary");
    assert_eq!(focus(&app), "Primary");
    send(&mut app, "a11y-focus:@Backup");
    assert_eq!(focus(&app), "Backup");
    send(&mut app, "a11y-focus:#Ids::Other");
    send(&mut app, "blur");
    assert_eq!(focus(&app), "Backup");
    send(&mut app, "a11y-activate:@Backup");
    assert_eq!(*log.borrow(), [vec!["Source".to_string()]]);
    assert!(named(&app, "Other"));
    Check::announced("Drop complete.").holds(&app).unwrap();
}

#[test]
fn touch_hints_match_accessible_drag_and_drop_actions() {
    let mut app = Harness::rx(580.0, 480.0, |_| {
        let view: rx::View<'_> = rx::column()
            .child(Listbox::labeled(|_, _: &u8| t("Source")).items([0]).drag_and_drop(DragAndDrop::new().draggable(|_, _| true)))
            .child(DropZone::new(t("Primary")).on_drop(|_, _| {}))
            .into();
        view.provide(craft_ui::env::Pref(craft_ui::condition::Pref::CoarsePointer), true)
    });
    Check::described("Source", "Double tap to start dragging.").holds(&app).unwrap();
    send(&mut app, "a11y-activate:@Source");
    Check::described("Source", "Dragging. Double tap to cancel drag.").holds(&app).unwrap();
    Check::described("Primary", "Double tap to drop.").holds(&app).unwrap();
    send(&mut app, "a11y-activate:@Source");
    assert_eq!(focus(&app), "Source");
    Check::announced("Drop canceled.").holds(&app).unwrap();
}

/// A row says how to drag it only while it can be dragged.
#[test]
fn a_rows_drag_hint_follows_the_rule() {
    let mut app = Harness::rx(580.0, 480.0, |cx| {
        let fixed = cx.input(false);
        let focused = cx.input(None::<u8>);
        let rows = cx.keyed::<u8, &'static str>();
        cx.insert(rows, 1, "Cell");
        rx::column()
            .child(Button::new(t("Fix")).on_click(move |cx| cx[fixed] = !cx[fixed]))
            .child(Listbox::labeled(|_, _: &u8| t("Option")).items([0])
                .drag_and_drop(DragAndDrop::new().draggable(|_, _| true).disabled_when(move |cx| cx[fixed])))
            .child(Tree::new(focused, |_| vec![TreeItem::new(0, t("Branch"))])
                .drag_and_drop(DragAndDrop::new().draggable(|_, _| true).disabled_when(move |cx| cx[fixed])))
            .child(rx::div().h(px(160.0)).child(Table::new(rows).row_label(|_, _| t("Row"))
                .column(|c| c.text(t("Name"), |_, name| t(name)))
                .drag_and_drop(DragAndDrop::new().draggable(|_, _| true).disabled_when(move |cx| cx[fixed]))))
            .into()
    });
    for hint in ["Press Enter to start dragging.", "", "Press Enter to start dragging."] {
        for (role, name) in [(Role::Option, "Option"), (Role::TreeItem, "Branch"), (Role::Row, "Row")] {
            let nodes = app.accessibility();
            let row = nodes.iter().find(|n| n.role == role && n.name == name).unwrap_or_else(|| panic!("{name} in {nodes:#?}"));
            assert_eq!(row.description, hint, "{name}");
        }
        app.click("Fix");
    }
}

#[test]
fn destination_recovery_and_mount_updates_follow_a_virtual_drag() {
    let mut app = Harness::rx(580.0, 480.0, |cx| {
        let shown = cx.input(true);
        let new = cx.input(false);
        rx::column()
            .child(Listbox::labeled(|_, _: &u8| t("Source")).items([0]).drag_and_drop(DragAndDrop::new()
                .on_drag_start(move |cx, _| cx.task(craft_ui::tasks::sleep(1000.0), move |cx, ()| {
                    cx[new] = true;
                    cx[shown] = false;
                }))))
            .child(rx::show(move |cx| cx[shown]).then(|_| DropZone::new(t("Primary")).on_drop(|_, _| {}).into()))
            .child(rx::show(move |cx| cx[new]).then(|_| DropZone::new(t("Backup")).on_drop(|_, _| {}).into()))
            .child(rx::show(move |cx| cx[new]).then(|_| Button::new(t("Unrelated")).into()))
            .into()
    });
    send(&mut app, "a11y-activate:@Source");
    send(&mut app, "a11y-focus:@Primary");
    assert_eq!(focus(&app), "Primary");
    app.advance(1400.0);
    assert_eq!(focus(&app), "Backup");
    assert!(!named(&app, "Primary"));
    assert!(!named(&app, "Unrelated"));
    send(&mut app, "a11y-activate:@Backup");
    assert!(named(&app, "Unrelated"));
}


#[test]
fn android_detail_one_click_completes_and_cancels_a_virtual_drag() {
    use craft_ui::{events::{Modifiers, MouseButton}, web::WebApp};
    let received = Rc::new(RefCell::new(Vec::new()));
    let log = received.clone();
    let mut web = WebApp::rx(390.0, 844.0, move |_| {
        let view: rx::View<'_> = rx::column()
            .child(Listbox::labeled(|_, _: &u8| t("Source")).items([0])
                .drag_and_drop(DragAndDrop::new().draggable(|_, _| true)))
            .child(DropZone::new(t("Destination")).on_drop(move |_, event| log.borrow_mut().extend(event.items.texts.iter().cloned())))
            .into();
        view.provide(craft_ui::env::Pref(craft_ui::condition::Pref::CoarsePointer), true)
    });
    web.frame(0.0);
    let mirroring = |web: &mut WebApp, name: &str| {
        let target = web.harness().accessibility().into_iter().find(|node| node.name == name).unwrap();
        web.a11y_action(target.id, 1);
        let center = target.bounds.center();
        web.pointer_down(center.0, center.1, MouseButton::Left, Modifiers::default());
        web.pointer_up(center.0, center.1, MouseButton::Left, Modifiers::default());
        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("a11y-virtual-drag.json");
        std::fs::write(&path, web.accessibility_update(true)).unwrap();
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/a11y_dom.mjs");
        match std::process::Command::new("node")
            .arg(script).arg("--touch-activate").arg(path).arg(target.id.to_string()).output()
        {
            Ok(event) => {
                assert!(event.status.success(), "{}", String::from_utf8_lossy(&event.stderr));
                assert_eq!(String::from_utf8(event.stdout).unwrap().trim(), format!("{} 0", target.id));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => eprintln!("skipping the JS mirror check: no node ({error})"),
            Err(error) => panic!("could not run the JS mirror check: {error}"),
        }
        web.a11y_action(target.id, 0);
    };
    mirroring(&mut web, "Source");
    Check::described("Source", "Double tap to cancel drag.").holds(web.harness()).unwrap();
    mirroring(&mut web, "Source");
    Check::announced("Drop canceled.").holds(web.harness()).unwrap();
    assert!(received.borrow().is_empty());
    mirroring(&mut web, "Source");
    mirroring(&mut web, "Destination");
    assert_eq!(received.borrow().as_slice(), ["Source"]);
    Check::announced("Drop complete.").holds(web.harness()).unwrap();
}
