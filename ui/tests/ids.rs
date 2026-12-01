//! Element ids as keys (`STYLING.md` §4.9, `ID_EXAMPLES.md` version B):
//! paths of typed names, id scopes, kit parts under their owner, and the
//! duplicate check.

use craft_ui::components::{Button, Dialog, DropdownMenu, MenuItem};
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page {
    Issues,
    Settings,
}
impl IdKey for Page {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Issues {
    NewIssue,
    Row(u32),
}
impl IdKey for Issues {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Detail {
    Dialog,
}
impl IdKey for Detail {}

#[test]
fn an_id_scope_prefixes_every_id_inside() {
    let mut app = Harness::new(400.0, 300.0, |_| {
        column()
            .child(id_scope(Page::Issues, column().child(Button::new().id(Issues::NewIssue).label("New")).child(column().id(Issues::Row(42)).child("Row 42"))))
            .child(id_scope(Page::Settings, column().id(Issues::Row(42)).child("Same key, other page")))
            .into_view()
    });
    assert!(app.exists(Id::new(Page::Issues).child(Issues::NewIssue)));
    assert!(app.exists(Id::new(Page::Issues).child(Issues::Row(42))));
    assert!(app.exists(Id::new(Page::Settings).child(Issues::Row(42))), "the same key in two scopes is two ids");
    assert!(!app.exists(Issues::NewIssue), "outside its scope the bare key names nothing");
    assert_eq!(app.text(Id::new(Page::Issues).child(Issues::Row(42))), "Row 42");
    app.click(Id::new(Page::Issues).child(Issues::NewIssue));
}

#[test]
fn id_scopes_nest() {
    let app = Harness::new(300.0, 200.0, |_| id_scope(Page::Issues, id_scope(Detail::Dialog, column().id(Issues::Row(1)).child("x"))));
    assert!(app.exists(Id::new(Page::Issues).child(Detail::Dialog).child(Issues::Row(1))));
}

#[test]
fn a_dialogs_parts_are_named_under_its_id_though_it_mounts_in_the_overlay() {
    let (_root, ()) = root(|cx| {
        let open = cx.signal(true);
        let view = id_scope(Page::Issues, Dialog::new(open).id(Detail::Dialog).title("Edit").content(|_| column().child("Body").into_view()));
        let mut app = Harness::mount(cx, 600.0, 400.0, view);
        let close = Id::new(Page::Issues).child(Detail::Dialog).child(Part::Close);
        assert!(app.exists(close), "the close button is <dialog id> / Part::Close");
        app.click(close);
        assert!(!open.get(), "and it closes the dialog");
    });
}

#[test]
fn parts_of_an_unnamed_component_follow_the_nearest_named_ancestor() {
    // A menu without an id, inside a row with one: its panel is the row's.
    let (_root, ()) = root(|cx| {
        let view = column()
            .id(Issues::Row(7))
            .child(DropdownMenu::new().trigger(Button::new().label("Actions")).menu(|menu| menu.item(MenuItem::new("Rename"))))
            .into_view();
        let mut app = Harness::mount(cx, 400.0, 300.0, view);
        app.click("Actions");
        assert!(app.exists(Id::new(Issues::Row(7)).child(Part::Content)), "the panel in the overlay is Row(7) / Part::Content");
    });
}

#[test]
fn delegation_matches_on_typed_segments() {
    let id = Id::new(Page::Issues).child(Issues::Row(9)).child(Part::Close);
    let event = match (id.get::<Page>(), id.get::<Issues>(), id.last::<Part>()) {
        (Some(Page::Issues), Some(Issues::Row(n)), Some(Part::Close)) => format!("close row {n}"),
        _ => String::new(),
    };
    assert_eq!(event, "close row 9");
}

#[test]
fn two_live_elements_with_one_id_are_reported() {
    let _ = craft_ui::take_warnings();
    let _app = Harness::new(300.0, 200.0, |_| column().child(column().id(Issues::Row(1)).child("a")).child(column().id(Issues::Row(1)).child("b")).into_view());
    let warnings = craft_ui::take_warnings();
    assert!(warnings.iter().any(|w| w.contains("duplicate id Issues::Row(1)")), "{warnings:?}");
}

#[test]
fn a_removed_element_frees_its_id() {
    let (_root, ()) = root(|cx| {
        let shown = cx.signal(true);
        let mut app = Harness::mount(cx, 300.0, 200.0, show(move || shown.get(), |_| column().id(Issues::Row(3)).child("here").into_view()).into_view());
        assert!(app.exists(Issues::Row(3)));
        shown.set(false);
        app.advance(0.0);
        assert!(!app.exists(Issues::Row(3)));
        shown.set(true);
        app.advance(0.0);
        assert!(app.exists(Issues::Row(3)), "and mounting it again finds it, with no duplicate warning");
        assert!(!craft_ui::take_warnings().iter().any(|w| w.contains("duplicate")));
    });
}

#[test]
fn scripts_name_ids_by_their_text_form() {
    let app = Harness::new(300.0, 200.0, |_| id_scope(Page::Issues, column().id(Issues::Row(5)).child("five")));
    assert!(app.exists("#Page::Issues / Issues::Row(5)"));
    assert_eq!(Id::new(Page::Issues).child(Issues::Row(5)).to_string(), "Page::Issues / Issues::Row(5)");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card {
    Row,
}
impl GroupKey for Card {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Other {
    Row,
}
impl GroupKey for Other {}

#[test]
fn a_group_is_matched_by_its_key_and_type() {
    let marker = craft_ui::style::rgb(0x123456);
    let shows_marker = |app: &Harness| app.paint().ops.iter().any(|op| format!("{op:?}").contains(&format!("{:?}", marker)));
    let mut app = Harness::new(300.0, 200.0, move |_| {
        column()
            .child(column().id(Issues::Row(1)).group(Card::Row).size_16().child(column().size_8().group_hover(Card::Row, move |s| s.bg(marker))))
            .child(column().id(Issues::Row(2)).group(Card::Row).size_16().child(column().size_8().group_hover(Other::Row, move |s| s.bg(marker))))
            .into_view()
    });
    assert!(!shows_marker(&app));
    app.hover(Issues::Row(1));
    assert!(shows_marker(&app), "hovering the group styles its descendant");
    app.hover(Issues::Row(2));
    assert!(!shows_marker(&app), "`Other::Row` is not `Card::Row`: names are told apart by type");
}
