//! The new component API (`craft_ui::rx`, `docs/history/REACTIVE.md` R2–R3) mounted in
//! the real element graph: a counter, a branch with its own state, and a
//! keyed list whose rows delete themselves.

use craft_ui::prelude::*;
use craft_ui::a11y::Role;
use craft_ui::rx::{self, Row, Ui, View, div, label, show, text};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Root, Count, Plus, Toggle, Branch, BranchCount, BranchPlus, Row(u32), Delete(u32), List }
impl Names<kind::Id> for Ids {}

fn counter<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let count = cx.input(0);
    div()
        .child(div().id(Ids::Count).child(text(move |cx| Text::data(format!("{}", cx[count])))))
        .child(rx::button().child(Text::untranslated("+")).id(Ids::Plus).on(Click, move |cx, _| cx[count] += 1))
        .into()
}

#[test]
fn a_counter_counts() {
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(Ids::Root).child(craft_ui::rx::view(counter)).into());
    assert_eq!(app.text(Ids::Count), "0");
    app.click(Ids::Plus).click(Ids::Plus);
    assert_eq!(app.text(Ids::Count), "2");
}

fn branchy<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let open = cx.input(true);
    div()
        .child(rx::button().child(Text::untranslated("toggle")).id(Ids::Toggle).on(Click, move |cx, _| cx[open] = !cx[open]))
        .child(show(move |cx| cx[open]).then(|Row { cx, .. }| {
            // The branch's own state: fresh each time it shows.
            let n = cx.input(0);
            div().id(Ids::Branch)
                .child(div().id(Ids::BranchCount).child(text(move |cx| Text::data(format!("{}", cx[n])))))
                .child(rx::button().child(Text::untranslated("+")).id(Ids::BranchPlus).on(Click, move |cx, _| cx[n] += 1))
                .into()
        }))
        .into()
}

#[test]
fn a_branch_keeps_its_state_while_shown_and_loses_it_when_hidden() {
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(Ids::Root).child(craft_ui::rx::view(branchy)).into());
    app.click(Ids::BranchPlus).click(Ids::BranchPlus);
    assert_eq!(app.text(Ids::BranchCount), "2");
    app.click(Ids::Toggle);
    assert!(!app.exists(Ids::Branch), "hidden");
    app.click(Ids::Toggle);
    assert_eq!(app.text(Ids::BranchCount), "0", "a fresh branch");
}

fn list<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let items = cx.input(vec![1u32, 2, 3]);
    div().id(Ids::List)
        .child(for_each(move |cx| cx[items].clone()).key(|id| *id).row(move |Row { cx, item, .. }| {
            let id = cx[item];
            div().id(Ids::Row(id))
                .child(label(Text::data(&format!("item {id}"))))
                // A row's own handler removes the row (and frees it).
                .child(rx::button().child(Text::untranslated("x")).id(Ids::Delete(id)).on(Click, move |cx, _| { let id = cx[item]; cx[items].retain(|&i| i != id) }))
                .into()
        }))
        .into()
}

#[test]
fn rows_remove_themselves_and_free_their_elements() {
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(Ids::Root).child(craft_ui::rx::view(list)).into());
    assert_eq!(app.text(Ids::List), "item 1 x item 2 x item 3 x");
    let before = app.element_count();
    app.click(Ids::Delete(2));
    assert!(!app.exists(Ids::Row(2)));
    assert_eq!(app.text(Ids::List), "item 1 x item 3 x");
    assert_eq!(app.element_count(), before - 4, "the row, its label, and its button with its caption went");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum More { Root, Bar, Grow, Keys, Typed, Hover }
impl Names<kind::Id> for More {}

fn more<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let wide = cx.input(false);
    let keys = cx.input(String::new());
    let hovered = cx.input(false);
    div()
        .child(div().id(More::Bar).h(px(10.0)).style_with(move |cx, s| s.w(px(if cx[wide] { 200.0 } else { 50.0 }))))
        .child(rx::button().child(Text::untranslated("grow")).id(More::Grow).on(Click, move |cx, _| cx[wide] = true))
        .child(div().id(More::Keys).w(px(100.0)).h(px(20.0)).focusable()
            .on(KeyDown, move |cx, e| if let Key::Char(c) = e.key { cx[keys].push(c) })
            .on(Typed, move |cx, t| cx[keys].push_str(t))
            .child(div().id(More::Typed).child(text(move |cx| Text::data(cx[keys].clone())))))
        .child(div().id(More::Hover).w(px(40.0)).h(px(40.0)).on(Hover, move |cx, &on| cx[hovered] = on)
            .style_with(move |cx, s| if cx[hovered] { s.w(px(60.0)) } else { s }))
        .into()
}

#[test]
fn styles_follow_cells_and_every_handler_kind_reaches_its_closure() {
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(More::Root).child(craft_ui::rx::view(more)).into());
    assert_eq!(app.bounds(More::Bar).width, 50.0);
    app.click(More::Grow);
    assert_eq!(app.bounds(More::Bar).width, 200.0, "the style followed the cell");
    app.click(More::Keys);
    app.press(Key::Char('a'));
    app.type_text("bc");
    assert!(app.text(More::Typed).contains('a') && app.text(More::Typed).contains("bc"), "{}", app.text(More::Typed));
    app.hover(More::Hover);
    assert_eq!(app.bounds(More::Hover).width, 60.0, "hover reached its handler");
}


#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Route { Root, Open(u32), Detail, Back, Load, Loaded }
impl Names<kind::Id> for Route {}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen { List, Item(u32) }

/// `when` hands its branch the payload; a handler starts a task its scope
/// owns, and the task's completion writes in that scope.
fn routed<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let screen = cx.input(Screen::List);
    let loaded = cx.input(String::new());
    div()
        .child(rx::button().child(Text::untranslated("open 7")).id(Route::Open(7)).on(Click, move |cx, _| cx[screen] = Screen::Item(7)))
        .child(show(move |cx| match cx[screen] { Screen::Item(id) => Some(id), Screen::List => None }).then(move |Row { cx: _, item: id, .. }| {
            div().id(Route::Detail)
                .child(text(move |cx| Text::data(format!("item {}", cx[id]))))
                .child(rx::button().child(Text::untranslated("back")).id(Route::Back).on(Click, move |cx, _| cx[screen] = Screen::List))
                .child(rx::button().child(Text::untranslated("load")).id(Route::Load).on(Click, move |cx, _| {
                    let id = cx[id];
                    cx.task(async move { format!("details of {id}") }, move |cx, text| cx[loaded] = text);
                }))
                .into()
        }))
        .child(div().id(Route::Loaded).child(text(move |cx| Text::data(cx[loaded].clone()))))
        .into()
}

#[test]
fn a_branch_gets_its_payload_and_a_handler_starts_scoped_work() {
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(Route::Root).child(craft_ui::rx::view(routed)).into());
    assert!(!app.exists(Route::Detail));
    app.click(Route::Open(7));
    assert_eq!(app.text(Route::Detail), "item 7 back load");
    app.click(Route::Load);
    assert_eq!(app.text(Route::Loaded), "details of 7", "the task ran and its completion wrote");
    app.click(Route::Back);
    assert!(!app.exists(Route::Detail));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum States { Root, Card, Other }
impl Names<kind::Id> for States {}

#[test]
fn hover_focus_and_active_styles_follow_the_pointer_and_focus() {
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(States::Root).child(craft_ui::rx::view(|_| {
        div()
            .child(div().id(States::Card).w(px(50.0)).h(px(20.0)).focusable()
                .when(State::Hover, |s| s.w(px(80.0))).when(State::Focus, |s| s.h(px(30.0))))
            .child(div().id(States::Other).w(px(20.0)).h(px(20.0)).focusable())
            
    })).into());
    assert_eq!(app.bounds(States::Card).width, 50.0);
    app.hover(States::Card);
    assert_eq!(app.bounds(States::Card).width, 80.0, "hovered");
    app.click(States::Card);
    assert_eq!(app.bounds(States::Card).height, 30.0, "focused");
    app.hover(States::Other);
    app.click(States::Other);
    assert_eq!((app.bounds(States::Card).width, app.bounds(States::Card).height), (50.0, 20.0), "neither, once both moved on");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Anim { Root, Bar, Open }
impl Names<kind::Id> for Anim {}

/// `engine_claims::a_transition_eases_and_lands_exactly`, on the new API.
#[test]
fn a_transition_eases_and_lands_exactly() {
    let mut app = Harness::rx(400.0, 100.0, |_| craft_ui::rx::column().id(Anim::Root).child(craft_ui::rx::view(|cx| {
        let open = cx.input(false);
        let width = cx.animated(move |cx| if cx[open] { 200.0 } else { 0.0 }, 300.0);
        div()
            .child(div().id(Anim::Bar).h(px(16.0)).style_with(move |cx, s| s.w(px(cx[width]))))
            .child(rx::button().child(Text::untranslated("open")).id(Anim::Open).on(Click, move |cx, _| cx[open] = true))
            
    })).into());
    assert_eq!(app.bounds(Anim::Bar).width, 0.0);
    app.click(Anim::Open);
    let mut last = 0.0;
    for _ in 0..10 {
        app.advance(25.0);
        let w = app.bounds(Anim::Bar).width;
        assert!(w >= last && w <= 200.0, "{last} -> {w}");
        last = w;
    }
    assert!(last > 0.0 && last < 200.0, "midway at {last}");
    app.advance(500.0);
    assert_eq!(app.bounds(Anim::Bar).width, 200.0, "lands exactly");
    app.frame();
    app.advance(100.0);
    assert!(app.frame().damage.is_empty(), "a landed transition does nothing");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page { Root, A, B }
impl Names<kind::Id> for Page {}

#[test]
fn a_component_mounted_twice_under_id_scopes_keeps_its_ids_apart() {
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(Page::Root).child(craft_ui::rx::view(|_| {
        div()
            .child(rx::id_scope(Page::A, rx::view(counter)))
            .child(rx::id_scope(Page::B, rx::view(counter)))
            .child(rx::id_scope(Page::A, rx::view(list)))
            
    })).into());
    app.click(Id::new(Page::A).child(Ids::Plus));
    app.click(Id::new(Page::B).child(Ids::Plus)).click(Id::new(Page::B).child(Ids::Plus));
    assert_eq!((app.text(Id::new(Page::A).child(Ids::Count)), app.text(Id::new(Page::B).child(Ids::Count))), ("1".to_string(), "2".to_string()));
    // Rows, mounted later by their list, are under the scope too.
    app.click(Id::new(Page::A).child(Ids::Delete(2)));
    assert!(!app.exists(Id::new(Page::A).child(Ids::Row(2))) && app.exists(Id::new(Page::A).child(Ids::Row(3))));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Calc { Root, Header, Plot, Keypad }
impl Names<kind::Id> for Calc {}

/// Sheet row 31 (`developer_feedback.rs`) on the new API: a growing item
/// between a fixed header and a content-sized keypad.
#[test]
fn a_growing_item_takes_what_is_left() {
    let mut app = Harness::rx(300.0, 400.0, |_| craft_ui::rx::column().id(Calc::Root).size_full().child(craft_ui::rx::view(|_| {
        let key = |k: &str| rx::button().child(Text::data(k)).w(px(60.0)).h(px(40.0));
        div().flex_col().size_full()
            .child(div().id(Calc::Header).h(px(40.0)).child(label(Text::untranslated("Calculator"))))
            .item(div().id(Calc::Plot), |it| it.flex_1())
            .child(div().id(Calc::Keypad).child(div().flex_row().child(key("7")).child(key("8"))).child(div().flex_row().child(key("4")).child(key("5"))))
            
    })).into());
    for h in [400.0, 600.0, 250.0] {
        app.resize(300.0, h);
        let (plot, keypad) = (app.bounds(Calc::Plot), app.bounds(Calc::Keypad));
        assert!((keypad.height - 80.0).abs() < 0.51, "the keypad keeps its content height at {h}: {keypad:?}");
        assert!((plot.y - 40.0).abs() < 0.51 && (plot.bottom() - keypad.y).abs() < 0.51 && (keypad.bottom() - h).abs() < 0.51, "the plot fills what is left at {h}: {plot:?}");
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Query { Root, Box, Mode }
impl Names<kind::Id> for Query {}

/// Layout outputs are cells: a rule reading an element's bounds follows
/// layout, so a container query is an ordinary rule.
#[test]
fn a_rule_follows_an_elements_laid_out_bounds() {
    let mut app = Harness::rx(600.0, 200.0, |_| craft_ui::rx::column().id(Query::Root).size_full().child(craft_ui::rx::view(|cx| {
        let bounds = cx.bounds_cell();
        div().id(Query::Box).w_full().bounds(bounds)
            .child(div().id(Query::Mode).child(text(move |cx| Text::data(if cx[bounds].width < 400.0 { "narrow" } else { "wide" }))))
            
    })).into());
    assert_eq!(app.text(Query::Mode), "wide");
    app.resize(300.0, 200.0);
    assert_eq!(app.text(Query::Mode), "narrow", "followed the resize");
    app.resize(700.0, 200.0);
    assert_eq!(app.text(Query::Mode), "wide");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Gone { Root, Closer, Log }
impl Names<kind::Id> for Gone {}

/// Handlers are engine nodes the graph calls by id: when one of an
/// element's handlers ends the element's scope (the mouse-down closes it),
/// the element's later handlers in the same dispatch (the click) are stale
/// and do nothing; nothing reads freed memory.
#[test]
fn a_handler_that_removes_its_element_leaves_the_rest_stale() {
    let mut app = Harness::rx(300.0, 200.0, |_| craft_ui::rx::column().id(Gone::Root).child(craft_ui::rx::view(|cx| {
        let open = cx.input(true);
        let clicks = cx.input(0u32);
        div()
            .child(show(move |cx| cx[open]).then(move |_| {
                div().id(Gone::Closer).w(px(80.0)).h(px(30.0))
                    .on(MouseDown(craft_ui::events::MouseButton::Left), move |cx, _| cx[open] = false)
                    .on(Click, move |cx, _| cx[clicks] += 1)
                    .into()
            }))
            .child(div().id(Gone::Log).child(text(move |cx| Text::data(format!("{} {}", cx[open], cx[clicks])))))
            
    })).into());
    app.click(Gone::Closer);
    assert_eq!(app.text(Gone::Log), "false 0", "the click handler went with its scope");
    assert!(!app.exists(Gone::Closer));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Order { Root, Insert, Reverse, Item(u32) }
impl Names<kind::Id> for Order {}

/// A keyed region's rows follow the items' order: a new key mounts at its
/// place, not last, and moved items move their rows (keeping their state).
#[test]
fn keyed_rows_follow_the_items_order() {
    let mut app = Harness::rx(300.0, 400.0, |_| craft_ui::rx::column().id(Order::Root).child(craft_ui::rx::view(|cx| {
        let items = cx.input(vec![1u32, 2, 4]);
        div()
            .child(for_each(move |cx| cx[items].clone()).key(|i| *i).row(|row| {
                let i = row.cx[row.item];
                div().id(Order::Item(i)).h(px(20.0)).child(label(Text::data(&format!("{i}")))).into()
            }))
            .child(rx::components::Button::new(Text::untranslated("insert")).id(Order::Insert).on_click(move |cx| cx[items].insert(2, 3)))
            .child(rx::components::Button::new(Text::untranslated("reverse")).id(Order::Reverse).on_click(move |cx| cx[items].reverse()))
            
    })).into());
    let ys = |app: &Harness, keys: &[u32]| keys.iter().map(|&k| app.bounds(Order::Item(k)).y).collect::<Vec<_>>();
    app.click(Order::Insert);
    let y = ys(&app, &[1, 2, 3, 4]);
    assert!(y.windows(2).all(|w| w[0] < w[1]), "3 mounted between 2 and 4: {y:?}");
    app.click(Order::Reverse);
    let y = ys(&app, &[4, 3, 2, 1]);
    assert!(y.windows(2).all(|w| w[0] < w[1]), "reversed: {y:?}");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Said { Root, Text }
impl Names<kind::Id> for Said {}

/// A message keeps its key: found by it, shown as text, and shown as its
/// key in the identity locale.
#[test]
fn a_message_is_found_by_its_key() {
    use craft_ui::strings::{KitMessage, Locale};
    let app = Harness::rx(300.0, 200.0, |_| craft_ui::rx::column().id(Said::Root).child(craft_ui::rx::view(|_| div().id(Said::Text).child(rx::label(KitMessage::Next)).child(rx::components::Button::new(KitMessage::Close)))).into());
    assert!(app.exists(Role::Text.named(KitMessage::Next)), "found by its key");
    assert!(app.exists(Role::Button.named(KitMessage::Close)), "a button named by its message");
    assert_eq!(app.text(Said::Text), "Next Close");
    env::set(env::Locale, Locale::Identity);
    rx::mount(Said::Root, |_| div().child(rx::label(KitMessage::Previous)).into());
    assert!(app.exists(Role::Text.named(KitMessage::Previous)));
    assert!(app.accessibility().iter().any(|n| n.name.contains("KitMessage::Previous")), "its key in the identity locale");
    env::set(env::Locale, Locale::Translated);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Density { Comfortable, Compact }
impl Names<kind::Pref> for Density {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Prefs { Root, Row, Toggle }
impl Names<kind::Id> for Prefs {}

/// A row styles itself by an app preference, chosen from a handler here.
#[test]
fn a_style_follows_a_preference() {
    env::set(env::Pref(Density::Comfortable), true);
    env::set(env::Pref(Density::Compact), false);
    let mut app = Harness::rx(300.0, 200.0, |_| craft_ui::rx::column().id(Prefs::Root).items_start().child(craft_ui::rx::view(|cx| {
        let compact = cx.input(false);
        div()
            .child(div().id(Prefs::Row).h(px(40.0)).w(px(100.0)).when(env::Pref(Density::Compact), |s| s.h(px(24.0))))
            .child(rx::components::Button::new(Text::untranslated("density")).id(Prefs::Toggle).on_click(move |cx| {
                cx[compact] = !cx[compact];
                env::set(env::Pref(Density::Compact), cx[compact]);
                env::set(env::Pref(Density::Comfortable), !cx[compact]);
            }))
            
    })).into());
    assert_eq!(app.bounds(Prefs::Row).height, 40.0);
    app.click(Prefs::Toggle);
    assert_eq!(app.bounds(Prefs::Row).height, 24.0, "compact");
    app.click(Prefs::Toggle);
    assert_eq!(app.bounds(Prefs::Row).height, 40.0, "comfortable again");
    env::set(env::Pref(Density::Compact), true);
    env::set(env::Pref(Density::Comfortable), false);
    app.advance(16.0);
    assert_eq!(app.bounds(Prefs::Row).height, 24.0, "chosen from outside");
    env::set(env::Pref(Density::Comfortable), true);
    env::set(env::Pref(Density::Compact), false);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Data { Root, Shown, Next, Reload, Like, Likes }
impl Names<kind::Id> for Data {}

/// Server state: a resource follows its key, a newer fetch cancels the one
/// in flight, the last value stays while the next loads, and reload fetches
/// again. An optimistic like is a handler writing the cell before its task
/// lands.
#[test]
fn a_resource_follows_its_key_and_a_like_is_optimistic() {
    use craft_ui::tasks::sleep;
    use std::cell::Cell;
    use std::rc::Rc;
    let fetches = Rc::new(Cell::new(0u32));
    let counted = fetches.clone();
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(Data::Root).child(craft_ui::rx::view(move |cx| {
        let page = cx.input(0u32);
        let counted = counted.clone();
        let people = cx.resource(move |cx| cx[page], move |p| {
            counted.set(counted.get() + 1);
            async move { sleep(300.0).await; format!("page {p}") }
        });
        let server = cx.input(41u32);
        let shown = cx.input(41u32);
        div()
            .child(div().id(Data::Shown).child(text(move |cx| Text::data(format!("{} {}", cx[people.value].clone().unwrap_or_else(|| "-".into()), if cx[people.pending] { "loading" } else { "ready" })))))
            .child(rx::components::Button::new(Text::untranslated("next")).id(Data::Next).on_click(move |cx| cx[page] += 1))
            .child(rx::components::Button::new(Text::untranslated("reload")).id(Data::Reload).on_click(move |cx| people.reload(cx)))
            .child(rx::components::Button::new(Text::untranslated("like")).id(Data::Like).on_click(move |cx| {
                cx[shown] += 1;
                cx.task(async { sleep(300.0).await }, move |cx, ()| { cx[server] += 1; cx[shown] = cx[server]; });
            }))
            .child(div().id(Data::Likes).child(text(move |cx| Text::data(format!("{}", cx[shown])))))
            
    })).into());
    assert_eq!(app.text(Data::Shown), "- loading");
    app.advance(400.0);
    assert_eq!(app.text(Data::Shown), "page 0 ready");
    app.click(Data::Next);
    app.advance(100.0);
    app.click(Data::Next);
    assert_eq!(app.text(Data::Shown), "page 0 loading", "the last value stays while the next loads");
    // Page 1's fetch would land now, had it not been cancelled.
    app.advance(250.0);
    assert_eq!(app.text(Data::Shown), "page 0 loading", "page 1's fetch was cancelled");
    app.advance(100.0);
    assert_eq!(app.text(Data::Shown), "page 2 ready");
    app.click(Data::Reload);
    assert_eq!(app.text(Data::Shown), "page 2 loading");
    app.advance(400.0);
    assert_eq!(app.text(Data::Shown), "page 2 ready");
    assert_eq!(fetches.get(), 4);

    app.click(Data::Like);
    assert_eq!(app.text(Data::Likes), "42", "at once");
    app.advance(400.0);
    assert_eq!(app.text(Data::Likes), "42", "settled on the server's count");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Themes { Root, Page, Dark, Row, Fixed, Add }
impl Names<kind::Id> for Themes {}

/// Styles that use theme tokens follow the window's theme; a subtree with
/// its own theme keeps it, rows mounted into it later too; fixed colors
/// stay fixed.
#[test]
fn styles_follow_the_theme_and_a_subtree_keeps_its_own() {
    use craft_ui::theme::Theme;
    env::set(env::Theme, Theme::light().into());
    let mut app = Harness::rx(400.0, 400.0, |_| craft_ui::rx::column().id(Themes::Root).items_start().child(craft_ui::rx::view(|cx| {
        let rows = cx.input(Vec::<u32>::new());
        div()
            .child(div().id(Themes::Page).w(px(50.0)).h(px(20.0)).bg(colors().background))
            .child(div().id(Themes::Fixed).w(px(50.0)).h(px(20.0)).bg(rgb(0x123456)))
            .child(env::provide(env::Theme, Theme::dark().into(), move |_| div().id(Themes::Dark).w(px(50.0)).h(px(20.0)).bg(colors().background)
                .child(for_each(move |cx| cx[rows].clone()).key(|i| *i).row(|_| div().id(Themes::Row).w(px(20.0)).h(px(10.0)).bg(colors().background).into()))))
            .child(rx::components::Button::new(Text::untranslated("add")).id(Themes::Add).on_click(move |cx| cx[rows].push(1)))
            
    })).into());
    let fill = |app: &Harness, id: Themes| {
        let b = app.bounds(id);
        app.paint().ops.iter().rev().find_map(|op| match op {
            craft_ui::render::PaintOp::Quad { bounds, background: Some(bg), .. } if *bounds == b => Some(format!("{bg:?}")),
            _ => None,
        }).expect("a fill")
    };
    let (light, dark) = (fill(&app, Themes::Page), fill(&app, Themes::Dark));
    assert_ne!(light, dark, "the subtree has its own theme");
    let fixed = fill(&app, Themes::Fixed);
    app.click(Themes::Add);
    assert_eq!(fill(&app, Themes::Row), dark, "a row mounted later is under it too");
    env::set(env::Theme, Theme::dark().into());
    app.advance(16.0);
    assert_eq!(fill(&app, Themes::Page), dark, "the page follows the window's theme");
    assert_eq!(fill(&app, Themes::Dark), dark);
    assert_eq!(fill(&app, Themes::Fixed), fixed);
    env::set(env::Theme, Theme::light().into());
    app.advance(16.0);
    assert_eq!(fill(&app, Themes::Page), light, "and back");
    assert_eq!(fill(&app, Themes::Dark), dark, "the subtree kept its own");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Flat { Root, A, B, C }
impl Names<kind::Id> for Flat {}

/// A region takes no part in layout: its rows are laid out as children of
/// its parent, and a hidden branch adds no gap.
#[test]
fn a_region_adds_no_box_of_its_own() {
    let mut app = Harness::rx(400.0, 200.0, |_| craft_ui::rx::column().id(Flat::Root).items_start().child(craft_ui::rx::view(|cx| {
        let shown = cx.input(false);
        rx::row().gap(Axes::BOTH, px(10.0))
            .child(div().id(Flat::A).w(px(20.0)).h(px(20.0)).on(Click, move |cx, _| cx[shown] = !cx[shown]))
            .child(show(move |cx| cx[shown]).then(|_| div().id(Flat::B).w(px(20.0)).h(px(20.0)).into()))
            .child(div().id(Flat::C).w(px(20.0)).h(px(20.0)))
            
    })).into());
    let (a, c) = (app.bounds(Flat::A), app.bounds(Flat::C));
    assert_eq!(c.x, a.x + 30.0, "one gap, not two: {a:?} {c:?}");
    app.click(Flat::A);
    let b = app.bounds(Flat::B);
    assert_eq!((b.x, app.bounds(Flat::C).x), (a.x + 30.0, a.x + 60.0), "the branch's row in its place among its siblings");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cond { Root, Row, Delete, Away, Box, Wide }
impl Names<kind::Id> for Cond {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum G { Row }
impl Names<kind::Group> for G {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Pane { Main }
impl Names<kind::Container> for Pane {}

/// Style conditions on the graph's state: a child styles itself by its
/// group's hover, and a box by its container's width.
#[test]
fn conditions_follow_a_groups_hover_and_a_containers_width() {
    use craft_ui::condition::AnyContainer;
    let mut app = Harness::rx(400.0, 300.0, |_| craft_ui::rx::column().id(Cond::Root).items_start().child(craft_ui::rx::view(|cx| {
        let wide = cx.input(true);
        div()
            .child(rx::row().id(Cond::Row).group(G::Row).w(px(200.0)).h(px(30.0))
                .child(div().id(Cond::Delete).w(px(20.0)).h(px(20.0)).bg(rgb(0xff0000)).opacity(0.0).when(State::group(G::Row, State::Hover), |s| s.opacity(1.0))))
            .child(div().id(Cond::Away).w(px(20.0)).h(px(20.0)))
            .child(div().container(Pane::Main).style_with(move |cx, s| s.w(px(if cx[wide] { 300.0 } else { 100.0 })))
                .child(div().id(Cond::Box).h(px(10.0)).w(px(10.0)).when(AnyContainer.width_at_least(200.0), |s| s.w(px(50.0)))))
            .child(rx::components::Button::new(Text::untranslated("narrow")).id(Cond::Wide).on_click(move |cx| cx[wide] = false))
            
    })).into());
    let opacity = |app: &Harness| {
        let b = app.bounds(Cond::Delete);
        app.paint().ops.iter().find_map(|op| match op { craft_ui::render::PaintOp::Quad { bounds, opacity, .. } if *bounds == b => Some(*opacity), _ => None })
    };
    assert_eq!(opacity(&app), None, "hidden: not painted");
    app.hover(Cond::Row);
    assert_eq!(opacity(&app), Some(1.0), "shown on the group's hover");
    app.hover(Cond::Away);
    assert_eq!(opacity(&app), None, "and hidden again");
    assert_eq!(app.bounds(Cond::Box).width, 50.0, "a wide container");
    app.click(Cond::Wide);
    assert_eq!(app.bounds(Cond::Box).width, 10.0, "a narrow one");
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Later { Dark, Bump }
impl Names<kind::Id> for Later {}

/// A rule that runs again after mounting runs under the context it was
/// built in: in a dark subtree of a light window, it still reads the
/// subtree's theme.
#[test]
fn a_rule_that_runs_later_reads_its_subtrees_context() {
    env::set(env::Theme, craft_ui::theme::Theme::light().into());
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let n = cx.input(0u32);
        rx::column()
            .child(env::provide(env::Theme, craft_ui::theme::Theme::dark().into(), move |_| {
                div().id(Later::Dark).child(text(move |cx| Text::data(format!("{} {}", cx[n], craft_ui::theme::theme().dark))))
            }))
            .child(rx::button().id(Later::Bump).on(Click, move |cx, _| cx[n] += 1).child(Text::untranslated("bump")))
            .into()
    });
    assert_eq!(app.text(Later::Dark), "0 true");
    app.click(Later::Bump);
    assert_eq!(app.text(Later::Dark), "1 true", "the rule ran again under its subtree's theme");
}
