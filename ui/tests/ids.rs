//! Element ids as keys (`docs/history/STYLING.md` §4.9, `docs/history/ID_EXAMPLES.md` version B):
//! paths of typed names, id scopes, kit parts under their owner, and the
//! duplicate check.

use craft_ui::rx::components::{Button, Dialog, DropdownMenu, MenuBar};
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page {
    Issues,
    Settings,
}
impl Names<kind::Id> for Page {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Issues {
    NewIssue,
    Row(u32),
}
impl Names<kind::Id> for Issues {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Detail {
    Dialog,
}
impl Names<kind::Id> for Detail {}

#[test]
fn an_id_scope_prefixes_every_id_inside() {
    let mut app = Harness::rx(400.0, 300.0, |_| {
        column()
            .child(id_scope(Page::Issues, column().child(Button::new(Text::untranslated("New")).id(Issues::NewIssue)).child(column().id(Issues::Row(42)).child(Text::untranslated("Row 42")))))
            .child(id_scope(Page::Settings, column().id(Issues::Row(42)).child(Text::untranslated("Same key, other page"))))
            .into()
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
    let app = Harness::rx(300.0, 200.0, |_| id_scope(Page::Issues, id_scope(Detail::Dialog, column().id(Issues::Row(1)).child(Text::untranslated("x")))));
    assert!(app.exists(Id::new(Page::Issues).child(Detail::Dialog).child(Issues::Row(1))));
}

#[test]
fn a_dialogs_parts_are_named_under_its_id_though_it_mounts_in_the_overlay() {
    let mut app = Harness::rx(600.0, 400.0, |cx| {
        let open = cx.input(true);
        id_scope(Page::Issues, Dialog::new(open).id(Detail::Dialog).title(Text::untranslated("Edit")).content(|_| column().child(Text::untranslated("Body")).into()))
    });
    let close = Id::new(Page::Issues).child(Detail::Dialog).child(Part::Close);
    assert!(app.exists(close), "the close button is <dialog id> / Part::Close");
    app.click(close);
    // Once its exit has played.
    app.advance(craft_ui::motion::Motion::Dialog.ms() + 1.0);
    assert!(!app.exists("Body"), "and it closes the dialog");
}

#[test]
fn parts_of_an_unnamed_component_follow_the_nearest_named_ancestor() {
    // A menu without an id, inside a row with one: its panel is the row's.
    let mut app = Harness::rx(400.0, 300.0, |_| {
        column()
            .id(Issues::Row(7))
            .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("Actions"))).menu(|menu| menu.item(Text::untranslated("Rename"), |_| {})))
            .into()
    });
    app.click("Actions");
    assert!(app.exists(Id::new(Issues::Row(7)).child(Part::Content)), "the panel in the overlay is Row(7) / Part::Content");
}

#[test]
fn submenu_parts_are_named_under_their_own_triggers() {
    let mut app = Harness::rx(650.0, 450.0, |_| {
        column().id(Issues::Row(7))
            .child(DropdownMenu::new().trigger(Button::new(Text::untranslated("Actions"))).menu(|menu| {
                menu.submenu(Text::untranslated("Share"), |sub| sub
                    .submenu(Text::untranslated("Export"), |nested| nested.item(Text::untranslated("Download"), |_| {})))
            })).into()
    });
    app.click("Actions");
    let menu = Id::new(Issues::Row(7)).child(Part::Content);
    app.hover("@Share");
    let share = menu.child(Part::Item(0)).child(Part::Content);
    assert!(app.exists(menu) && app.exists(share));
    app.hover("@Export");
    let export = share.child(Part::Item(0)).child(Part::Content);
    assert!(app.exists(menu) && app.exists(share) && app.exists(export));
    assert!(!craft_ui::debug::take_warnings().iter().any(|w| w.contains("duplicate id")));
}

#[test]
fn menu_bar_panels_follow_their_titles_when_switching_menus() {
    let _ = craft_ui::debug::take_warnings();
    let mut app = Harness::rx(400., 300., |_| {
        MenuBar::new().id(Issues::Row(7))
            .menu(Text::untranslated("File"), |m| m.item(Text::untranslated("New"), |_| {}))
            .menu(Text::untranslated("Edit"), |m| m.item(Text::untranslated("Undo"), |_| {}))
            .into()
    });
    let bar = Id::new(Issues::Row(7));
    let file = bar.child(Part::Item(0));
    let edit = bar.child(Part::Item(1));
    app.click("File");
    assert!(app.exists(file.child(Part::Content)) && app.exists("New"));
    app.press(Key::Right);
    assert!(app.exists(edit.child(Part::Content)) && app.exists("Undo"));
    app.advance(craft_ui::motion::Motion::Fast.ms() + 1.);
    assert!(!app.exists(file.child(Part::Content)) && app.exists(edit.child(Part::Content)));
    app.hover(edit).hover(file);
    assert!(app.exists(file.child(Part::Content)) && app.exists("New"));
    let warnings = craft_ui::debug::take_warnings();
    assert!(!warnings.iter().any(|w| w.contains("duplicate id")), "{warnings:?}");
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
    let _ = craft_ui::debug::take_warnings();
    let _app = Harness::rx(300.0, 200.0, |_| column().child(column().id(Issues::Row(1)).child(Text::untranslated("a"))).child(column().id(Issues::Row(1)).child(Text::untranslated("b"))).into());
    let warnings = craft_ui::debug::take_warnings();
    assert!(warnings.iter().any(|w| w.contains("duplicate id Issues::Row(1)")), "{warnings:?}");
}

#[test]
fn a_removed_element_frees_its_id() {
    let shown = HostCell::new(true);
    let s = shown.clone();
    let mut app = Harness::rx(300.0, 200.0, move |_| show(move |cx| s.get(cx)).then(|_| column().id(Issues::Row(3)).child(Text::untranslated("here")).into()).into());
    assert!(app.exists(Issues::Row(3)));
    shown.set(false);
    app.advance(0.0);
    assert!(!app.exists(Issues::Row(3)));
    shown.set(true);
    app.advance(0.0);
    assert!(app.exists(Issues::Row(3)), "and mounting it again finds it, with no duplicate warning");
    assert!(!craft_ui::debug::take_warnings().iter().any(|w| w.contains("duplicate")));
}

#[test]
fn scripts_name_ids_by_their_text_form() {
    let app = Harness::rx(300.0, 200.0, |_| id_scope(Page::Issues, column().id(Issues::Row(5)).child(Text::untranslated("five"))));
    assert!(app.exists("#Page::Issues / Issues::Row(5)"));
    assert_eq!(Id::new(Page::Issues).child(Issues::Row(5)).to_string(), "Page::Issues / Issues::Row(5)");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card {
    Row,
}
impl Names<kind::Group> for Card {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Other {
    Row,
}
impl Names<kind::Group> for Other {}

#[test]
fn a_group_is_matched_by_its_key_and_type() {
    let marker = craft_ui::style::rgb(0x123456);
    let shows_marker = |app: &Harness| app.paint().ops.iter().any(|op| format!("{op:?}").contains(&format!("{:?}", marker)));
    let mut app = Harness::rx(300.0, 200.0, move |_| {
        column()
            .child(column().id(Issues::Row(1)).group(Card::Row).size_16().child(column().size_8().when(State::group(Card::Row, State::Hover), move |s| s.bg(marker))))
            .child(column().id(Issues::Row(2)).group(Card::Row).size_16().child(column().size_8().when(State::group(Other::Row, State::Hover), move |s| s.bg(marker))))
            .into()
    });
    assert!(!shows_marker(&app));
    app.hover(Issues::Row(1));
    assert!(shows_marker(&app), "hovering the group styles its descendant");
    app.hover(Issues::Row(2));
    assert!(!shows_marker(&app), "`Other::Row` is not `Card::Row`: names are told apart by type");
}
