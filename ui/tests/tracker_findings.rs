//! Regressions for what building `ui/tracker` found (its PAIN_POINTS.md):
//! shortcuts on every OS, a badge's long count, a growing multi-line item,
//! a router whose pages use the app's state and take parameters,
//! selections that follow cells, inputs bound to records and settings, and
//! data shared across windows.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::keymap::{self, Action};
use craft_ui::rx::components::{Badge, Button, Select, Switch};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::rx::{Shared, dark, switch};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Count, Row, Col, Page, Go(u32), Title, Shown, Query, Field, Status, Dark, Mark, Done(u32), Name(u32) }
impl Names<kind::Id> for Ids {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cmd { Bump }
impl Action for Cmd {}

/// `Shortcut::primary` fires with this OS's primary modifier (Control on
/// Linux and Windows, Command on macOS), pressed either way a test can.
#[test]
fn a_primary_shortcut_fires_with_this_platforms_modifier() {
    keymap::reset();
    keymap::bind(Shortcut::primary(Key::Char('k')), Cmd::Bump);
    let mut app = Harness::rx(200.0, 100.0, |cx| {
        let n = cx.input(0);
        row().child(text(move |cx| Text::data(cx[n].to_string())).id(Ids::Count)).on_action(Cmd::Bump, move |cx| cx[n] += 1).into()
    });
    app.press_shortcut(Shortcut::primary(Key::Char('k')));
    app.press_with(Key::Char('k'), Modifiers::primary());
    assert_eq!(app.text(Ids::Count), "2");
    assert_eq!(craft_ui::platform::primary_is_command(), cfg!(target_os = "macos"));
    keymap::reset();
}

/// A badge's count wider than its circle ("99+") grows it into a pill.
#[test]
fn a_long_badge_count_is_not_clipped() {
    let app = Harness::rx(300.0, 100.0, |_| row().p_4().child(label(Text::fixed("Issues"))).child(Badge::new().count(|_| 192)).into());
    // The text's box, as the inspector reports it: `x,y WxH`.
    let report = app.inspect("99+");
    let size = report.lines().find_map(|l| l.trim().strip_prefix("bounds ")).and_then(|b| b.split(' ').nth(1)).unwrap_or_default();
    let (w, h) = size.split_once('x').map(|(w, h)| (w.parse::<f32>().unwrap(), h.parse::<f32>().unwrap())).unwrap();
    assert!(w > 16.0 && h <= 16.0, "on one line, wider than the circle: {w}x{h}");
}

/// A multi-line column that grows along a row keeps its height across it.
#[test]
fn a_growing_column_keeps_its_lines() {
    let app = Harness::rx(600.0, 300.0, |_| {
        column().child(row().id(Ids::Row).p_4().child(label(Text::fixed("KEY")))
            .item(column().id(Ids::Col).child(label(Text::fixed("first line"))).child(label(Text::fixed("second line"))), |it| it.flex_1()))
            .into()
    });
    assert_eq!(app.bounds(Ids::Col).height, 40.0, "both lines");
    assert_eq!(app.bounds(Ids::Row).height, 72.0, "the row holds them");
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Route { Home, Item(u32) }

/// A router's pages use the app's state, and a page with a parameter is
/// built again for each value (no stale page from the previous one).
#[test]
fn a_router_page_uses_app_state_and_follows_its_parameter() {
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let route = cx.input(Route::Home);
        let visits = cx.input(0u32);
        column()
            .child(Button::new(Text::fixed("1")).id(Ids::Go(1)).on_click(move |cx| cx[route] = Route::Item(1)))
            .child(Button::new(Text::fixed("2")).id(Ids::Go(2)).on_click(move |cx| cx[route] = Route::Item(2)))
            .child(switch(move |cx| cx[route])
                .content_or_default(Route::Home, move |_| text(move |cx| Text::data(format!("home {}", cx[visits]))).id(Ids::Page).into())
                .content_match(|r: &Route| match r { Route::Item(id) => Some(*id), _ => None }, move |cx, id| {
                    // Page state, made per item.
                    let opened = cx.input(id * 100);
                    cx.ctx()[visits] += 1;
                    text(move |cx| Text::data(format!("item {}", cx[opened]))).id(Ids::Page).into()
                }))
            .into()
    });
    assert_eq!(app.text(Ids::Page), "home 0");
    app.click(Ids::Go(1));
    assert_eq!(app.text(Ids::Page), "item 100");
    app.click(Ids::Go(2));
    assert_eq!(app.text(Ids::Page), "item 200", "the page for item 2, not item 1's");
}

#[derive(Clone, PartialEq, Debug)]
struct Task { title: String, status: u8, done: bool }

/// A selection follows a cell (a search box), and inputs bind to a field of
/// an entry (a lens, a controlled select) and to a setting.
#[test]
fn selections_follow_cells_and_inputs_bind_to_records() {
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let tasks = cx.keyed::<u32, Task>();
        for (id, title) in [(1, "write docs"), (2, "ship"), (3, "write tests")] {
            cx.ctx().insert(tasks, id, Task { title: title.into(), status: 0, done: false });
        }
        let query = cx.input(String::new());
        let shown = cx.filter(tasks, move |cx, t| t.title.contains(cx[query].as_str()));
        let one = cx.alloc(craft_ui::rx::Entry::new(tasks, 1));
        let title = cx.alloc(lens(one, |t: &Task| &t.title, |t: &mut Task| &mut t.title));
        column()
            .child(TextInput::new(query).id(Ids::Query))
            .child(text(move |cx| Text::data(cx.iter(tasks).filter(|(_, t)| t.title.contains(cx[query].as_str())).count().to_string())).id(Ids::Shown))
            .child(for_each_in(shown).row(|EntryRow { cx: _, item, .. }| {
                let id = *item.key();
                text(move |cx| Text::data(cx[item].title.clone())).id(Ids::Name(id)).into()
            }))
            // The first task's title, edited in place.
            .child(TextInput::new(title).id(Ids::Field))
            .child(Select::new(Binding::split(move |cx| Some(cx[one].status), move |cx, s| if let Some(s) = s { cx[one].status = s })).items([0u8, 1, 2]).id(Ids::Status))
            .child(text(move |cx| Text::data(format!("{} / {}", cx[one].title, cx[one].status))).id(Ids::Title))
            .child(Switch::new(Binding::split(|cx| dark(cx), |_, on| env::set(env::Theme, if on { Theme::dark() } else { Theme::light() }.into()))).accessibility_label(Text::fixed("Dark")).id(Ids::Dark))
            .into()
    });
    app.click(Ids::Query).type_text("write");
    assert!(app.exists(Ids::Name(1)) && app.exists(Ids::Name(3)) && !app.exists(Ids::Name(2)), "the selection follows the search box");
    app.click(Ids::Field).press(Key::End).type_text("!");
    assert!(app.text(Ids::Title).starts_with("write docs!"), "the field edits the entry: {}", app.text(Ids::Title));
    assert_eq!(app.text(Ids::Name(1)), "write docs!", "and its row follows");
    app.click(Ids::Status).press(Key::Down).press(Key::Down).press(Key::Enter);
    assert!(app.text(Ids::Title).ends_with("/ 2") || app.text(Ids::Title).ends_with("/ 1"), "the select writes the field: {}", app.text(Ids::Title));
    let was = theme().dark;
    app.click(Ids::Dark);
    assert_ne!(theme().dark, was, "the switch sets the theme");
    app.click(Ids::Dark);
    assert_eq!(theme().dark, was);
}

/// Two windows see one shared collection: a write in either reaches the
/// other, a write from outside reaches both, and each keeps per-key rows.
#[test]
fn windows_share_a_collection() {
    let tasks: Shared<u32, Task> = Shared::new();
    tasks.insert(1, Task { title: "write".into(), status: 0, done: false });
    tasks.insert(2, Task { title: "ship".into(), status: 0, done: false });
    fn window(tasks: Shared<u32, Task>) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> { move |cx| {
        let shared = cx.shared(&tasks);
        let open = cx.filter(shared, |_, t| !t.done);
        column().child(for_each_in(open).row(|EntryRow { cx: _, item, .. }| {
            let id = *item.key();
            row().child(text(move |cx| Text::data(cx[item].title.clone())).id(Ids::Name(id)))
                .child(Button::new(Text::fixed("Done")).id(Ids::Done(id)).on_click(move |cx| cx[item].done = true))
                .into()
        })).into()
    } }
    let mut a = Harness::rx(300.0, 200.0, window(tasks.clone()));
    let mut b = Harness::rx(300.0, 200.0, window(tasks.clone()));
    a.click(Ids::Done(1));
    assert!(!a.exists(Ids::Name(1)));
    assert!(!b.exists(Ids::Name(1)), "done in a, gone from b too");
    assert!(tasks.get(&1).is_some_and(|t| t.done), "in the store");
    tasks.update(&2, |t| t.title.push('!'));
    tasks.insert(3, Task { title: "rest".into(), status: 0, done: false });
    for w in [&mut a, &mut b] {
        assert_eq!(w.text(Ids::Name(2)), "ship!");
        assert_eq!(w.text(Ids::Name(3)), "rest");
    }
    drop(b);
    a.click(Ids::Done(3));
    assert!(tasks.get(&3).is_some_and(|t| t.done), "the other window closed; this one still writes");
}

#[allow(dead_code)]
fn unused(_: Ids) { let _ = Ids::Mark; }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum More { Chip, Pick, Recent(u32), Bar, Load }
impl Names<kind::Id> for More {}

/// A stretched child's explicit minimum is a floor under its content, not a
/// replacement for it: a fit-content parent fits the content.
#[test]
fn an_explicit_minimum_does_not_hide_content_from_a_fitted_parent() {
    let app = Harness::rx(400.0, 100.0, |_| {
        row().child(div().w_fit().child(div().id(More::Chip).min_w_4().child(text(|_| Text::data("99+".to_string()))))).into()
    });
    assert!(app.bounds(More::Chip).width > 20.0, "content wider than the 16px minimum: {:?}", app.bounds(More::Chip));
}

#[derive(Clone, PartialEq, Debug)]
struct Person { name: &'static str }

/// The smaller conveniences the tracker wanted: a select naming ids without
/// a newtype, a selection's first entries, a progress bar from a fraction,
/// the current theme changed in one line, familiar token names, and a
/// resource's loaded value.
#[test]
fn the_smaller_conveniences() {
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let people = cx.keyed::<u32, Person>();
        for (id, name) in [(1, "Ada"), (2, "Grace"), (3, "Alan")] { cx.ctx().insert(people, id, Person { name }); }
        let chosen = cx.input(Some(2u32));
        let by_name = cx.sort_by(people, |_, p| p.name);
        let first_two = cx.first(by_name, 2);
        let fetch = cx.resource(|_| (), |_| async { craft_ui::tasks::sleep(100.0).await; 42 });
        column()
            .child(Select::labeled(chosen, move |cx, id| Text::data(cx.get(people, id).map(|p| p.name.to_string()).unwrap_or_default())).items([1, 2, 3]).id(More::Pick))
            .child(for_each_in(first_two).row(|EntryRow { cx: _, item, .. }| { let id = *item.key(); text(move |cx| Text::data(cx[item].name.to_string())).id(More::Recent(id)).into() }))
            .child(div().id(More::Bar).w(px(200.0)).child(craft_ui::rx::components::Progress::fraction(|_| Some(0.5))))
            .child(text(move |cx| Text::data(match fetch.loaded(cx) { Some(n) => n.to_string(), None => "loading".into() })).id(More::Load))
            .child(div().bg(ColorToken::Card).border_color(Sides::ALL, ColorToken::Destructive))
            .child(craft_ui::rx::components::Tag::new(Text::fixed("x")).with_variant(craft_ui::components::TagVariant::Danger))
            .into()
    });
    assert_eq!(app.text(More::Pick), "Grace", "the id shows as its name");
    assert!(app.exists(More::Recent(1)) && app.exists(More::Recent(3)) && !app.exists(More::Recent(2)), "the first two by name: Ada, Alan");
    assert_eq!(app.text(More::Load), "loading");
    app.advance(150.0);
    assert_eq!(app.text(More::Load), "42");
    let accent = rgb(0x16a34a).into();
    env::set(env::Theme, theme().with_accent(accent).into());
    assert_eq!(theme().color(ColorToken::Primary), accent);
    env::set(env::Theme, craft_ui::theme::Theme::light().into());
}
