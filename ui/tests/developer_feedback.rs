//! Regression tests from the Rust UI developer-feedback workbook: each
//! test runs a row's "Suggested test" against craft_ui headlessly and names
//! the row it comes from. Rows about platforms craft_ui does not target
//! (native shells, QML, DAW hosts, WebViews, installers, licensing,
//! toolchains) are out of scope; rows already covered elsewhere name that
//! test.
//!
//! A value the test changes from outside the app is a [`HostCell`]; a value
//! it reads back is shown under an id (`Value`) or mirrored into a shared
//! cell by an effect.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::a11y::Role;
use craft_ui::rx::components::Popover;
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::rx::{self, button};
use craft_ui::web::WebApp;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Panel, Anchored, Header, Plot, Keypad, Field, Other, List, Row(u32), Name(u32), Menu, Open, Bump(u8), Save, Value }
impl Names<kind::Id> for Ids {}

fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }
fn shift_ctrl() -> Modifiers { Modifiers { control: true, shift: true, ..Modifiers::default() } }

/// Row 30, "Express relationships directly on resize": a button anchored
/// to its panel's bottom right stays there while the panel resizes and its
/// label changes length.
#[test]
fn row30_an_anchored_button_stays_anchored_through_resize_and_relabel() {
    let label = HostCell::new(String::from("Save"));
    let l = label.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| column().id(Ids::Panel).size_full().p(px(12.0)).justify_end().items_end()
        .child(button().id(Ids::Anchored).px(px(12.0)).py(px(6.0)).child(text(move |cx| l.get(cx)))).into());
    let check = |app: &Harness, w: f32, h: f32| {
        let b = app.bounds(Ids::Anchored);
        assert!((b.right() - (w - 12.0)).abs() < 0.51 && (b.bottom() - (h - 12.0)).abs() < 0.51, "anchored at {w}x{h}: {b:?}");
    };
    check(&app, 400.0, 300.0);
    app.resize(640.0, 480.0);
    label.set(String::from("Enregistrer les modifications"));
    app.frame();
    check(&app, 640.0, 480.0);
    app.resize(320.0, 200.0);
    check(&app, 320.0, 200.0);
}

/// Row 31, "Allow a flexible child anywhere among siblings": a stretching
/// plot between a fixed header and a content-sized keypad takes exactly
/// the space left, at any window height.
#[test]
fn row31_a_flexible_child_between_fixed_and_content_sized_siblings() {
    let mut app = Harness::rx(300.0, 400.0, |_| {
        let key = |k: &'static str| button().w(px(60.0)).h(px(40.0)).child(craft_ui::rx::Text::data(k));
        column().size_full()
            .child(row().id(Ids::Header).h(px(40.0)).child(craft_ui::rx::Text::fixed("Calculator")))
            .item(column().id(Ids::Plot).bg(rgb(0xdbeafe)), |it| it.flex_1())
            .child(column().id(Ids::Keypad).child(row().child(key("7")).child(key("8")).child(key("9"))).child(row().child(key("4")).child(key("5")).child(key("6"))))
            .into()
    });
    for h in [400.0, 600.0, 250.0] {
        app.resize(300.0, h);
        let (header, plot, keypad) = (app.bounds(Ids::Header), app.bounds(Ids::Plot), app.bounds(Ids::Keypad));
        assert_eq!(header.height, 40.0);
        assert!((keypad.height - 80.0).abs() < 0.51, "the keypad keeps its content height: {keypad:?}");
        assert!((plot.y - 40.0).abs() < 0.51 && (plot.bottom() - keypad.y).abs() < 0.51 && (keypad.bottom() - h).abs() < 0.51, "the plot fills what is left at {h}: {plot:?}");
    }
}

/// Row 32, "Size grids and popups correctly on first display": a
/// content-sized popup with a long label is placed once; it does not jump
/// on the frames after it opens.
#[test]
fn row32_a_content_sized_popup_does_not_jump_after_it_opens() {
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let open = cx.input(false);
        column().p(px(20.0))
            .child(button().id(Ids::Open).child(craft_ui::rx::Text::fixed("Options")).on_click(move |cx| cx[open] = true))
            .child(show(move |cx| cx[open], |_| portal(column().id(Ids::Menu).p(px(8.0)).bg(rgb(0xffffff))
                .child(craft_ui::rx::Text::fixed("An unusually long first option label that sets the width"))
                .child(craft_ui::rx::Text::fixed("Short")))))
            .into()
    });
    app.click(Ids::Open);
    let first = app.bounds(Ids::Menu);
    for _ in 0..3 {
        app.advance(16.0);
        assert_eq!(app.bounds(Ids::Menu), first, "the popup stays where it first showed");
    }
    assert!(first.width > 200.0, "sized by its long label on its first frame: {first:?}");
}

/// Row 39, "Support ordinary form editing inside repeated rows": rename the
/// third row, reorder it at once, and read the model back.
#[test]
fn row39_editing_a_repeated_row_then_reordering_keeps_the_edit_with_its_record() {
    let order = HostCell::new(vec![0u32, 1, 2, 3]);
    let names = Rc::new(RefCell::new(Vec::new()));
    let (o, mirror) = (order.clone(), names.clone());
    let mut app = Harness::rx(400.0, 400.0, move |cx| {
        let records: Vec<&Input<'static, String>> = (0..4).map(|i| cx.input(format!("Item {i}"))).collect();
        let records: &[&Input<'static, String>] = cx.alloc(records);
        cx.effect(move |cx| records.iter().map(|r| cx[*r].clone()).collect::<Vec<_>>(), move |_, now| *mirror.borrow_mut() = now);
        column().id(Ids::List).child(each(move |cx| o.get(cx), |id: &u32| *id, move |row| {
            let id = row.cx.ctx()[row.item];
            rx::row().id(Ids::Row(id)).child(TextInput::new(records[id as usize]).id(Ids::Name(id))).into()
        })).into()
    });
    app.click(Ids::Name(2));
    app.press_with(Key::Char('a'), ctrl());
    app.type_text("Renamed");
    order.set(vec![2, 0, 1, 3]);
    app.frame();
    assert_eq!(names.borrow()[2], "Renamed", "the edit is in the record it was made in");
    assert_eq!(names.borrow()[0], "Item 0");
    assert!(app.bounds(Ids::Row(2)).y < app.bounds(Ids::Row(0)).y, "the edited row moved to the top");
    app.type_text("!");
    assert_eq!(names.borrow()[2], "Renamed!", "focus followed the moved row");
}

/// Row 40, "Keep stable widget identity independent of labels": two panels
/// with the same title, one renamed, both keep their places and state.
#[test]
fn row40_identically_titled_panels_keep_their_identity_when_one_is_renamed() {
    let titles = HostCell::new(vec![(1u32, String::from("Untitled")), (2u32, String::from("Untitled"))]);
    let t = titles.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| row().child(
        keyed(move |cx| t.get(cx).into_iter().map(|(id, title)| (id, (id, title))), move |row| {
            let item = row.item;
            let id = row.cx.ctx()[item].0;
            let count = row.cx.input(0u32);
            column().id(Ids::Row(id)).w(px(150.0))
                .child(text(move |cx| cx[item].1.clone()))
                .child(button().id(Ids::Bump(id as u8)).child(text(move |cx| format!("{}", cx[count]))).on_click(move |cx| cx[count] += 1))
                .into()
        })).into());
    app.click(Ids::Bump(2));
    let (a, b) = (app.bounds(Ids::Row(1)), app.bounds(Ids::Row(2)));
    let mut renamed = titles.peek();
    renamed[0].1 = String::from("Quarterly report");
    titles.set(renamed);
    app.frame();
    assert_eq!((app.bounds(Ids::Row(1)), app.bounds(Ids::Row(2))), (a, b), "both panels keep their positions");
    assert_eq!(app.text(Ids::Bump(2)), "1", "the second panel keeps its local state");
    assert_eq!(app.text(Ids::Bump(1)), "0");
}

/// Row 24, "Make component-state order hard to misuse": toggling a
/// conditional panel before stateful siblings leaves their state alone.
#[test]
fn row24_a_conditional_panel_does_not_shift_its_siblings_state() {
    fn counter<'b>(cx: &mut Ui<'b>, i: u8) -> View<'b> {
        let count = cx.input(0u32);
        button().id(Ids::Bump(i)).child(text(move |cx| format!("{}", cx[count]))).on_click(move |cx| cx[count] += 1).into()
    }
    let shown = HostCell::new(false);
    let s = shown.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| column()
        .child(show(move |cx| s.get(cx), |_| column().child(craft_ui::rx::Text::fixed("Panel")).into()))
        .child(view(|cx| counter(cx, 0)))
        .child(view(|cx| counter(cx, 1)))
        .into());
    app.click(Ids::Bump(1)).click(Ids::Bump(1));
    shown.set(true);
    app.frame();
    assert_eq!((app.text(Ids::Bump(0)), app.text(Ids::Bump(1))), (String::from("0"), String::from("2")));
    shown.set(false);
    app.frame();
    assert_eq!((app.text(Ids::Bump(0)), app.text(Ids::Bump(1))), (String::from("0"), String::from("2")));
}

/// Row 22, "Handle programmatic changes without feedback loops": an
/// effect normalizes the entry it watches; each keystroke settles in one
/// normalization, with no loop.
#[test]
fn row22_normalizing_an_entry_from_its_change_handler_settles() {
    let runs = Rc::new(Cell::new(0u32));
    let r = runs.clone();
    let mut web = WebApp::rx(400.0, 200.0, move |cx| {
        let value = cx.input(String::new());
        cx.effect(move |cx| cx[value].clone(), move |cx, v| {
            r.set(r.get() + 1);
            let upper = v.to_uppercase();
            if upper != v { cx[value] = upper; }
        });
        column().child(TextInput::new(value).id(Ids::Field)).child(text(move |cx| cx[value].clone()).id(Ids::Value)).into()
    });
    web.frame(0.0);
    web.harness().click(Ids::Field);
    let before = runs.get();
    for c in "abc".chars() { web.key_down(Key::Char(c), Modifiers::default()); }
    assert_eq!(web.harness().text(Ids::Value), "ABC");
    let ran = runs.get() - before;
    assert!(ran <= 6, "each key runs the effect for the edit and its normalization, no more: {ran}");
}

/// A field over a cell starting at `initial`, its value shown under
/// `Ids::Value`, with `beside` after it.
fn field(initial: &str, beside: bool) -> WebApp {
    let initial = String::from(initial);
    let mut web = WebApp::rx(400.0, 200.0, move |cx| {
        let value = cx.input(initial);
        let mut r = row().child(TextInput::new(value).id(Ids::Field));
        if beside { r = r.child(button().id(Ids::Other).child(craft_ui::rx::Text::fixed("Next"))); }
        column().child(r).child(text(move |cx| cx[value].clone()).id(Ids::Value)).into()
    });
    web.frame(0.0);
    web.harness().click(Ids::Field);
    web
}

fn value(web: &mut WebApp) -> String { web.harness().text(Ids::Value) }

/// Row 42, "Do not make focus traversal consume text-editing shortcuts":
/// word navigation beside another button keeps focus in the field.
#[test]
fn row42_word_navigation_stays_in_the_field() {
    let mut web = field("one two three", true);
    web.key_down(Key::End, Modifiers::default());
    for _ in 0..3 { web.key_down(Key::Left, ctrl()); }
    web.key_down(Key::Char('X'), Modifiers::default());
    assert_eq!(value(&mut web), "Xone two three", "three words left lands at the start, focus kept");
    for _ in 0..2 { web.key_down(Key::Right, ctrl()); }
    web.key_down(Key::Char('Y'), Modifiers::default());
    let now = value(&mut web);
    assert!(now.contains('Y') && now.len() == "Xone two three".len() + 1, "{now}");
}

/// Row 44, "Preserve expected native selection and clipboard behavior":
/// select a word, copy, paste, undo, in a rename field.
#[test]
fn row44_word_selection_copy_paste_and_undo() {
    let mut web = field("report final", false);
    web.key_down(Key::End, Modifiers::default());
    web.key_down(Key::Left, shift_ctrl());
    assert_eq!(web.copy_text().as_deref(), Some("final"));
    web.key_down(Key::Home, Modifiers::default());
    web.paste("final ");
    assert_eq!(value(&mut web), "final report final");
    web.key_down(Key::Char('z'), ctrl());
    assert_eq!(value(&mut web), "report final", "undo takes back the paste");
}

/// Row 46, "Make grapheme deletion well defined": Backspace through a
/// family emoji removes it whole, with no dangling joiner.
#[test]
fn row46_backspace_removes_a_family_emoji_whole() {
    let mut web = field("hi 👨‍👩‍👧‍👦", false);
    web.key_down(Key::End, Modifiers::default());
    web.key_down(Key::Backspace, Modifiers::default());
    assert_eq!(value(&mut web), "hi ", "one Backspace, one grapheme");
}

/// Row 56, "Keep focus and Back/Escape behavior consistent in overlays":
/// Escape closes a menu opened while typing; the draft goes on in place.
#[test]
fn row56_escape_closes_the_menu_and_the_draft_continues() {
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let value = cx.input(String::new());
        let open = cx.input(false);
        cx.effect(move |cx| cx[value].ends_with('@'), move |cx, at| if at { cx[open] = true });
        column()
            .child(Popover::new().open(open).trigger(TextInput::new(value).id(Ids::Field))
                .content(|_| column().id(Ids::Menu).child(craft_ui::rx::Text::fixed("@ada")).child(craft_ui::rx::Text::fixed("@grace")).into()))
            .child(text(move |cx| format!("{}|{}", cx[value], cx[open])).id(Ids::Value))
            .into()
    });
    web.frame(0.0);
    web.harness().click(Ids::Field);
    for c in "hi @".chars() { web.key_down(Key::Char(c), Modifiers::default()); }
    web.frame(16.0);
    assert!(value(&mut web).ends_with("|true") && web.harness().exists(Ids::Menu), "the mention menu opened");
    web.key_down(Key::Escape, Modifiers::default());
    web.frame(32.0);
    assert!(value(&mut web).ends_with("|false"), "Escape closed the menu");
    for c in "ada".chars() { web.key_down(Key::Char(c), Modifiers::default()); }
    assert_eq!(value(&mut web), "hi @ada|false", "the draft continued in place");
}

/// Row 77, "Make large tables cheap without rebuilding hidden cells":
/// 100,000 rows, scrolled midway, materialize only what shows.
#[test]
fn row77_a_hundred_thousand_rows_materialize_only_what_shows() {
    let mut app = Harness::rx(600.0, 400.0, |cx| {
        let list = rx::virtual_list(cx, |_| 100_000, 24.0, |row| {
            let i = row.cx.ctx()[row.item];
            rx::row().h(px(24.0))
                .child(column().w(px(120.0)).child(label(craft_ui::rx::Text::data(&format!("Row {i}")))))
                .child(column().w(px(120.0)).child(label(craft_ui::rx::Text::data(&format!("{:.2}", i as f64 * 1.5)))))
                .into()
        }).id(Ids::List).h(px(400.0));
        column().h(px(400.0)).child(list).into()
    });
    app.scroll(Ids::List, 24.0 * 50_000.0);
    assert!(app.exists("Row 50000"), "scrolled midway");
    let mounted = app.element_count();
    assert!(mounted < 300, "materialized {mounted} elements for 100,000 rows");
}

/// Row 88, "Test controls using roles and names": find Save by its
/// accessible name and activate it; an icon button with no name shows up
/// as unnamed.
#[test]
fn row88_controls_are_found_by_role_and_name() {
    let saved = Rc::new(Cell::new(false));
    let s = saved.clone();
    let mut app = Harness::rx(400.0, 200.0, move |_| row()
        .child(button().id(Ids::Save).child(craft_ui::rx::Text::fixed("Save")).on_click(move |_| s.set(true)))
        .child(button().id(Ids::Other).w(px(24.0)).h(px(24.0)))
        .into());
    app.click(Role::Button.labeled("Save"));
    assert!(saved.get(), "activated by role and name");
    let unnamed: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Button && n.name.is_empty()).collect();
    assert_eq!(unnamed.len(), 1, "the unnamed icon button is detectable");
}

/// Row 50, "Allow screen readers to read ordinary static content": static
/// text that never takes focus is in the accessibility tree, in order.
#[test]
fn row50_static_content_is_exposed_in_reading_order() {
    let app = Harness::rx(400.0, 300.0, |_| column()
        .child(label(craft_ui::rx::Text::fixed("Welcome")).text_xl())
        .child(craft_ui::rx::Text::fixed("Your trial ends in three days."))
        .child(button().child(craft_ui::rx::Text::fixed("Upgrade")))
        .child(craft_ui::rx::Text::fixed("Questions? Write to support."))
        .into());
    let names: Vec<String> = app.accessibility().into_iter().map(|n| n.name).filter(|n| !n.is_empty()).collect();
    let order = ["Welcome", "Your trial ends in three days.", "Upgrade", "Questions? Write to support."];
    let at: Vec<Option<usize>> = order.iter().map(|o| names.iter().position(|n| n == o)).collect();
    assert!(at.iter().all(Option::is_some), "every line is exposed: {names:?}");
    assert!(at.windows(2).all(|w| w[0] < w[1]), "in reading order: {names:?}");
}

/// Row 83, "Support live visual inspection": inspect a clipped widget and
/// find the ancestor that clips it.
#[test]
fn row83_the_inspector_names_the_clipping_ancestor() {
    let app = Harness::rx(400.0, 300.0, |_| column().id(Ids::Panel).w(px(100.0)).h(px(40.0)).overflow_hidden()
        .child(column().id(Ids::Anchored).w(px(300.0)).h(px(20.0)).child(craft_ui::rx::Text::fixed("Clipped content that runs past its panel"))).into());
    let report = app.inspect(Ids::Anchored);
    assert!(report.contains("Panel") && report.contains("clip true"), "the report shows the clipping ancestor: {report}");
}
