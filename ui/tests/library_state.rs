//! Components used as a library: an app reaches a component's state from
//! outside. Each piece of state a component keeps (whether a menu is open,
//! a select's search text, a field's caret, a rating's hover preview) can
//! be bound to a place the app owns: an input, or a field of its model
//! through a lens. The app reads it in rules and effects, and writes it to
//! drive the component; unbound, the component keeps its own.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::app::Harness;
use craft_ui::events::Key;
use craft_ui::rx::components::{ContextMenu, Dialog, DropdownMenu, HoverCard, MenuBar, Rating, Select};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::rx::model;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ids { Open, Close, Shown, Field, Trigger, Area, Card }
impl Names<kind::Id> for Ids {}

model! {
    /// The app's model: what its overlays show lives here, not in them.
    /// Each field is a handle of its own (`model.settings`): a component
    /// binds to it directly, and reading or writing it tracks that field
    /// alone.
    #[derive(Clone, Default, PartialEq)]
    struct Chrome: ChromeCells { settings: bool, menu: bool, theme: u32 }
}

#[test]
fn a_dialog_bound_to_a_model_field_opens_from_the_app_and_closes_into_it() {
    let mut app = Harness::rx(600.0, 500.0, |cx| {
        let model = cx.model(Chrome::default());
        column()
            .child(column().id(Ids::Open).w(px(80.0)).h(px(30.0)).on_click(move |cx| cx[model.settings] = true))
            .child(text(move |cx| format!("settings {}", cx[model.settings])).id(Ids::Shown))
            .child(Dialog::new(model.settings).title(craft_ui::rx::Text::fixed("Settings")))
            .into()
    });
    assert_eq!(app.text(Ids::Shown), "settings false");
    app.click(Ids::Open);
    app.advance(400.0);
    assert!(app.exists("Settings"), "the app's write opened it");
    app.press(Key::Escape);
    app.advance(400.0);
    assert!(!app.exists("Settings"));
    assert_eq!(app.text(Ids::Shown), "settings false", "its close is the model's");
}

#[test]
fn a_dropdown_menu_opens_from_outside_and_the_app_hears_it_open() {
    let mut app = Harness::rx(600.0, 500.0, |cx| {
        let model = cx.model(Chrome::default());
        // Observing: count every opening, however it opened.
        let opened = cx.input(0u32);
        cx.effect(move |cx| cx[model.menu], move |cx, on| if on { cx.ctx()[opened] += 1 });
        column()
            .child(column().id(Ids::Open).w(px(80.0)).h(px(30.0)).on_click(move |cx| cx[model.menu] = true))
            .child(text(move |cx| format!("opened {}", cx[opened])).id(Ids::Shown))
            .child(DropdownMenu::new().open(model.menu).trigger(column().id(Ids::Trigger).w(px(80.0)).h(px(30.0)).child(craft_ui::rx::Text::fixed("Actions"))).menu(|m| m.item(craft_ui::rx::Text::fixed("Rename"), |_| {})))
            .into()
    });
    app.click(Ids::Open);
    app.advance(300.0);
    assert!(app.exists("Rename"), "opened by the app");
    assert_eq!(app.text(Ids::Shown), "opened 1");
    app.click("Rename");
    app.advance(300.0);
    assert!(!app.exists("Rename"), "choosing closes it, in the app's cell");
    app.click(Ids::Trigger);
    app.advance(300.0);
    assert_eq!(app.text(Ids::Shown), "opened 2", "the trigger's opening is heard too");
}

#[test]
fn a_selects_open_state_and_search_text_are_the_apps() {
    let mut app = Harness::rx(600.0, 500.0, |cx| {
        let value = cx.input(None::<&'static str>);
        let open = cx.input(false);
        let query = cx.input(String::new());
        column()
            .child(column().id(Ids::Open).w(px(80.0)).h(px(30.0)).on_click(move |cx| { cx[query] = "ap".into(); cx[open] = true; }))
            .child(text(move |cx| format!("open {} query {:?}", cx[open], cx[query])).id(Ids::Shown))
            .child(Select::new(value).items(["Apple", "Grape", "Pear"]).searchable(true).open(open).query(query))
            .into()
    });
    app.click(Ids::Open);
    app.advance(300.0);
    assert!(app.exists("Apple") && app.exists("Grape") && !app.exists("Pear"), "opened and filtered by the app's text");
    app.type_text("p");
    assert_eq!(app.text(Ids::Shown), "open true query \"app\"", "what is typed is the app's to read");
    app.press(Key::Enter);
    app.advance(300.0);
    assert_eq!(app.text(Ids::Shown), "open false query \"app\"", "choosing closed it in the app's cell");
}

#[test]
fn a_fields_caret_and_selection_are_the_apps_to_read_and_move() {
    let mut app = Harness::rx(600.0, 500.0, |cx| {
        let value = cx.input(String::from("hello world"));
        let caret = cx.input(0usize);
        let anchor = cx.input(0usize);
        let field = cx.input(None::<craft_ui::view::ElementRef>);
        column()
            .child(TextInput::new(value).caret(caret).anchor(anchor).node_ref(field).id(Ids::Field))
            // Select "world" from outside, and give the field focus back
            // (a toolbar's "select word").
            .child(column().id(Ids::Open).w(px(80.0)).h(px(30.0)).on_click(move |cx| {
                cx[anchor] = 6;
                cx[caret] = 11;
                if let Some(el) = cx[field] { el.focus(); }
            }))
            .child(text(move |cx| format!("{} {} {}", cx[anchor], cx[caret], cx[value])).id(Ids::Shown))
            .into()
    });
    app.click(Ids::Field);
    app.press(Key::End);
    assert_eq!(app.text(Ids::Shown), "11 11 hello world", "the app reads where the caret went");
    app.click(Ids::Open);
    assert_eq!(app.text(Ids::Shown), "6 11 hello world");
    app.type_text("there");
    assert_eq!(app.text(Ids::Shown), "11 11 hello there", "typing replaced the range the app selected");
}

#[test]
fn a_ratings_hover_preview_is_the_apps() {
    let mut app = Harness::rx(600.0, 500.0, |cx| {
        let value = cx.input(2usize);
        let hovered = cx.input(0usize);
        column()
            .child(Rating::new(value).hovered(hovered).id(Ids::Field))
            .child(text(move |cx| match cx[hovered] { 0 => String::from("none"), n => format!("would give {n}") }).id(Ids::Shown))
            .into()
    });
    let stars = app.bounds(Ids::Field);
    app.hover(craft_ui::app::Target::Point(stars.x + 24.0 * 3.5, stars.y + stars.height / 2.0));
    assert_eq!(app.text(Ids::Shown), "would give 4");
}

#[test]
fn a_context_menu_a_menu_bar_and_a_hover_card_open_from_outside() {
    let mut app = Harness::rx(700.0, 500.0, |cx| {
        let context = cx.input(false);
        let bar = cx.input(None::<usize>);
        let card = cx.input(false);
        column()
            .child(column().id(Ids::Open).w(px(80.0)).h(px(30.0)).on_click(move |cx| { cx[context] = true; }))
            .child(column().id(Ids::Close).w(px(80.0)).h(px(30.0)).on_click(move |cx| { cx[bar] = Some(1); cx[card] = true; }))
            .child(MenuBar::new().open(bar).menu(craft_ui::rx::Text::fixed("File"), |m| m.item(craft_ui::rx::Text::fixed("New"), |_| {})).menu(craft_ui::rx::Text::fixed("Edit"), |m| m.item(craft_ui::rx::Text::fixed("Undo"), |_| {})))
            .child(ContextMenu::new().open(context).child(column().id(Ids::Area).w(px(200.0)).h(px(100.0))).menu(|m| m.item(craft_ui::rx::Text::fixed("Inspect"), |_| {})))
            .child(HoverCard::new(column().child(craft_ui::rx::Text::fixed("Ada")), |_| column().id(Ids::Card).child(craft_ui::rx::Text::fixed("Mathematician")).into()).open(card))
            .into()
    });
    app.click(Ids::Open);
    app.advance(300.0);
    let area = app.bounds(Ids::Area);
    let menu = app.bounds("Inspect");
    assert!(menu.x >= area.x && menu.y >= area.y && menu.y < area.y + area.height, "opened at the area's corner: {menu:?} in {area:?}");
    app.press(Key::Escape);
    app.advance(300.0);
    app.click(Ids::Close);
    app.advance(300.0);
    assert!(app.exists("Undo") && !app.exists("New"), "the bar's second menu, opened by the app");
    assert!(app.exists("Mathematician"), "the hover card, shown by the app");
}

/// A rule reading one field of a model runs again only when that field is
/// written: writes to the model's other fields (through their handles)
/// pass it by. An effect over the whole model's value skips equal results,
/// so reading `cx[model].menu` also applies only when `menu` changes,
/// though it computes again on every write to the model.
#[test]
fn a_rule_on_one_field_follows_that_field_alone() {
    use std::cell::Cell;
    use std::rc::Rc;
    let (field_runs, whole_runs, applied) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (f, w, a) = (field_runs.clone(), whole_runs.clone(), applied.clone());
    let mut app = Harness::rx(600.0, 500.0, move |cx| {
        let model = cx.model(Chrome::default());
        let (f, w, a) = (f.clone(), w.clone(), a.clone());
        cx.effect(move |cx| { f.set(f.get() + 1); cx[model.menu] }, |_, _| {});
        cx.effect(move |cx| { w.set(w.get() + 1); cx[model].menu }, move |_, _| a.set(a.get() + 1));
        column()
            .child(column().id(Ids::Open).w(px(80.0)).h(px(30.0)).on_click(move |cx| cx[model.theme] += 1))
            .child(column().id(Ids::Close).w(px(80.0)).h(px(30.0)).on_click(move |cx| cx[model.menu] = true))
            .child(DropdownMenu::new().open(model.menu).trigger(column().child(craft_ui::rx::Text::fixed("Actions"))).menu(|m| m.item(craft_ui::rx::Text::fixed("Rename"), |_| {})))
            .into()
    });
    let start = (field_runs.get(), whole_runs.get(), applied.get());
    for _ in 0..3 { app.click(Ids::Open); }
    assert_eq!(field_runs.get(), start.0, "writes to another field pass the field's rule by");
    assert_eq!(whole_runs.get(), start.1 + 3, "a rule reading the whole model runs on each");
    assert_eq!(applied.get(), start.2, "but its effect applies nothing: the field it returns is equal");
    app.click(Ids::Close);
    assert_eq!((field_runs.get(), applied.get()), (start.0 + 1, start.2 + 1), "the field's own write reaches both");
    assert!(app.exists("Rename"), "and the menu bound to it opened");
}
