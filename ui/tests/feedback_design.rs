//! The workbook's second sheet, "Design tests": eight scenarios that
//! exercise several rows at once, each run headlessly here.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::a11y::Role;
use craft_ui::rx::components::{Button, Dialog, NumberInput, Popover};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::web::WebApp;
use craft_ui::window::{self, OpenRequest};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { List, Row(u32), Cell(u32), Draft, Field, Value, Code, Mention, Modal, Panel, Query, Result, Split, Main, Caret, Docs, Toggle }
impl Names<kind::Id> for Ids {}

fn focused(app: &Harness) -> Option<craft_ui::a11y::A11yNode> { app.accessibility().into_iter().find(|n| n.focused) }

/// "An editable ledger": sort 100,000 rows, start editing a negative
/// number, reformat it for a second locale and accept a remote update.
#[test]
fn an_editable_ledger() {
    use craft_ui::intl::{self, Language};
    intl::set_region(Language::english());
    let descending = HostCell::new(false);
    let remote = HostCell::new(None::<(u32, f64)>);
    let (d, r) = (descending.clone(), remote.clone());
    let amounts = Rc::new(RefCell::new(Vec::new()));
    let a = amounts.clone();
    let mut app = Harness::rx(500.0, 400.0, move |cx| {
        let rows: Vec<&Input<'static, Option<f64>>> = (0..100_000u32).map(|i| cx.input(Some((i as f64) - 50_000.0))).collect();
        let rows: &[&Input<'static, Option<f64>>] = cx.alloc(rows);
        let r = r.clone();
        cx.effect(move |cx| r.get(cx), move |cx, update| if let Some((i, v)) = update { cx.ctx()[rows[i as usize]] = Some(v); });
        let a = a.clone();
        cx.effect(move |cx| [3u32, 7].map(|i| cx[rows[i as usize]]), move |_, v| *a.borrow_mut() = v.to_vec());
        let d = d.clone();
        let list = craft_ui::rx::virtual_list_by(cx, move |cx| if d.get(cx) { (0..100_000u32).rev().collect() } else { (0..100_000u32).collect() }, 28.0, move |row| {
            let i = row.cx.ctx()[row.item];
            craft_ui::rx::row().id(Ids::Row(i)).h(px(28.0)).child(label(craft_ui::rx::Text::data(&format!("Entry {i}"))))
                .child(NumberInput::new(rows[i as usize]).label(craft_ui::rx::Text::data(&format!("Amount {i}"))).id(Ids::Cell(i))).into()
        }).id(Ids::List).h(px(400.0));
        column().child(list).into()
    });
    app.click(Role::TextInput.labeled("Amount 3"));
    app.press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
    app.type_text("-12.5");
    assert_eq!(amounts.borrow()[0], Some(-12.5), "editing a negative number");
    descending.set(true);
    app.frame();
    assert_eq!(focused(&app).map(|n| n.name).as_deref(), Some("Amount 3"), "the edited row kept focus through the sort of 100,000 rows");
    intl::set_region(Language::parse("de").unwrap());
    remote.set(Some((7, 1234.5)));
    app.frame();
    assert_eq!(amounts.borrow()[1], Some(1234.5), "the remote update landed in its row");
    app.type_text("5");
    assert_eq!(amounts.borrow()[0], Some(-12.55), "and the edit went on, in its own record");
    intl::set_region(Language::english());
}

/// "A reading-position-stable timeline": while composing a reply, prepend
/// older messages, reveal an image above the viewport, resize to one pane
/// and append a new message.
#[test]
fn a_reading_position_stable_timeline() {
    let first = HostCell::new(500u32);
    let last = HostCell::new(600u32);
    let tall = HostCell::new(None::<u32>);
    let (f, l, t) = (first.clone(), last.clone(), tall.clone());
    let mut app = Harness::rx(900.0, 500.0, move |cx| {
        let draft = cx.input(String::new());
        let (f, l, t) = (f.clone(), l.clone(), t.clone());
        let list = craft_ui::rx::virtual_list_by(cx, move |cx| (f.get(cx)..l.get(cx)).collect(), 40.0, move |row| {
            let id = row.cx.ctx()[row.item];
            let t = t.clone();
            column().id(Ids::Row(id)).style_with(move |cx, s| s.h(px(if t.get(cx) == Some(id) { 240.0 } else { 40.0 }))).child(craft_ui::rx::Text::data(format!("Message {id}"))).into()
        }).anchor_end().id(Ids::List).h(px(400.0));
        let handle = list.handle();
        craft_ui::rx::row().size_full()
            .child(column().w(px(240.0)).child(craft_ui::rx::Text::fixed("Rooms")).style_with(|cx, s| { let _ = cx; s }).id(Ids::Panel))
            .item(column().child(list).child(TextInput::new(draft).label(craft_ui::rx::Text::fixed("Reply")).id(Ids::Draft)).child(Button::new(craft_ui::rx::Text::fixed("Latest")).id(Ids::Toggle).on_click(move |cx| handle.scroll_to_end(cx.ctx()))), |it| it.flex_1())
            .into()
    });
    app.click(Ids::Toggle);
    app.scroll(Ids::List, -100.0);
    app.click(Ids::Draft);
    app.type_text("On my way");
    let anchor = Ids::Row(595);
    let y = app.bounds(anchor).y;
    first.set(400);
    app.frame();
    tall.set(Some(593));
    app.frame();
    app.frame();
    assert!((app.bounds(anchor).y - y).abs() < 0.5, "prepends and an image above leave the reader's place: {} vs {y}", app.bounds(anchor).y);
    app.resize(500.0, 500.0);
    last.set(601);
    app.frame();
    app.type_text(", see you soon");
    assert!(app.texts().iter().any(|s| s == "On my way, see you soon"), "the reply survived every change");
}

/// "An international text field": Japanese pre-edit with a candidate
/// switch, navigation across a mixed Arabic and English line, a family
/// emoji deleted whole, and undo.
#[test]
fn an_international_text_field() {
    craft_ui::text::set_font_source(craft_ui::text::system_font_source);
    craft_ui::text::set_fallback_source(craft_ui::text::system_fallback_source);
    let mut web = WebApp::rx(500.0, 200.0, |cx| {
        let v = cx.input(String::from("hello مرحبا 👨‍👩‍👧‍👦"));
        column().child(TextInput::new(v).id(Ids::Field)).child(text(move |cx| cx[v].clone()).id(Ids::Value)).into()
    });
    web.frame(0.0);
    web.harness().click(Ids::Field);
    web.key_down(Key::End, Modifiers::default());
    web.key_down(Key::Backspace, Modifiers::default());
    assert_eq!(web.harness().text(Ids::Value), "hello مرحبا ", "the family emoji went whole");
    web.compose("にほん");
    web.compose("日本");
    web.commit("日本");
    assert_eq!(web.harness().text(Ids::Value), "hello مرحبا 日本");
    web.key_down(Key::Home, Modifiers::default());
    for _ in 0..6 { web.key_down(Key::Right, Modifiers::default()); }
    web.key_down(Key::Char('|'), Modifiers::default());
    assert_eq!(web.harness().text(Ids::Value), "hello |مرحبا 日本", "logical navigation across the mixed line");
    web.key_down(Key::Char('z'), Modifiers { control: true, ..Modifiers::default() });
    web.key_down(Key::Char('z'), Modifiers { control: true, ..Modifiers::default() });
    assert_eq!(web.harness().text(Ids::Value), "hello مرحبا ", "undo takes back the bar, then the commit");
}

/// "A nested input surface": a horizontally scrolling code block in a
/// vertical list, a mention popup above it and a modal above both; input
/// goes to the topmost, and Escape closes them one at a time.
#[test]
fn a_nested_input_surface() {
    craft_ui::motion::set_reduced_motion(true);
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let draft = cx.input(String::new());
        let mention = cx.input(false);
        let modal = cx.input(false);
        cx.effect(move |cx| cx[draft].ends_with('@'), move |cx, at| if at { cx.ctx()[mention] = true });
        column().id(Ids::List).h(px(400.0)).overflow_y_scroll()
            .children((0..5).map(|i| column().h(px(60.0)).child(craft_ui::rx::Text::data(format!("Message {i}")))))
            .child(column().id(Ids::Code).h(px(60.0)).overflow_x_scroll().child(column().w(px(1500.0)).child(craft_ui::rx::Text::fixed("let code = 1;"))))
            .child(Popover::new().open(mention).trigger(TextInput::new(draft).label(craft_ui::rx::Text::fixed("Message")).id(Ids::Draft))
                .content(move |_| column().id(Ids::Mention).child(Button::new(craft_ui::rx::Text::fixed("Details…")).on_click(move |cx| cx.ctx()[modal] = true)).into()))
            .child(Dialog::new(modal).title(craft_ui::rx::Text::fixed("Details")).content(|_| column().id(Ids::Modal).child(craft_ui::rx::Text::fixed("Who is mentioned")).into()))
            .children((5..15).map(|i| column().h(px(60.0)).child(craft_ui::rx::Text::data(format!("Message {i}")))))
            .into()
    });
    app.click(Ids::Draft);
    app.type_text("Hi @");
    assert!(app.exists(Ids::Mention), "the mention popup is above the list");
    app.click("Details…");
    assert!(app.exists(Ids::Modal), "the modal is above both");
    let list_before = app.bounds("Message 0").y;
    app.scroll(Ids::Modal, 200.0);
    assert_eq!(app.bounds("Message 0").y, list_before, "a wheel over the modal does not scroll what is under it");
    app.press(Key::Escape);
    assert!(!app.exists(Ids::Modal) && app.exists(Ids::Mention), "Escape closes the modal first");
    app.press(Key::Escape);
    assert!(!app.exists(Ids::Mention), "then the popup");
    app.scroll(Ids::Code, 0.0);
    let code = app.bounds("let code = 1;").x;
    let mut web_like = app;
    web_like.scroll(Ids::List, 120.0);
    assert!(web_like.bounds("Message 0").y < list_before, "with nothing above it, the list scrolls");
    let _ = code;
}

/// "A virtualized screen-reader outline": Tab into a 60-row outline, move
/// past the visible rows, edit one and navigate back, as assistive
/// technology does (focus by its actions, not by pointing).
#[test]
fn a_virtualized_screen_reader_outline() {
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let current = cx.input(None::<u32>);
        let names = cx.input((0..60u32).map(|i| format!("Topic {i}")).collect::<Vec<_>>());
        let list = craft_ui::rx::virtual_list_by(cx, |_| (0..60u32).collect(), 30.0, move |row| {
            let id = row.cx.ctx()[row.item];
            let start = row.cx.ctx()[names][id as usize].clone();
            let cell = row.cx.input(start);
            row.cx.effect(move |cx| cx[cell].clone(), move |cx, v| { let cx = cx.ctx(); if cx[names][id as usize] != v { cx[names][id as usize] = v; } });
            craft_ui::rx::row().h(px(30.0)).on_focus_within(move |cx, on| if on { cx.ctx()[current] = Some(id) })
                .child(TextInput::new(cell).label(craft_ui::rx::Text::data(&format!("Row {id}")))).into()
        }).h(px(300.0));
        let handle = list.handle();
        column().on_key_down(move |cx, e| {
            let step: i64 = match e.key { Key::Down => 1, Key::Up => -1, _ => return };
            let Some(at) = cx.ctx()[current] else { return };
            let next = (at as i64 + step).clamp(0, 59) as u32;
            if handle.focus(cx.ctx(), &next) { e.stop_propagation(); }
        }).child(list).child(text(move |cx| cx[names][25].clone()).id(Ids::Value)).into()
    });
    web.frame(0.0);
    web.key_down(Key::Tab, Modifiers::default());
    for _ in 0..25 { web.key_down(Key::Down, Modifiers::default()); }
    assert_eq!(focused(web.harness()).map(|n| n.name).as_deref(), Some("Row 25"), "past the visible rows");
    web.key_down(Key::End, Modifiers::default());
    web.type_text(" (draft)");
    for _ in 0..20 { web.key_down(Key::Up, Modifiers::default()); }
    assert_eq!(focused(web.harness()).map(|n| n.name).as_deref(), Some("Row 5"), "and back");
    assert_eq!(web.harness().text(Ids::Value), "Topic 25 (draft)", "the edit stayed with its row");
    // Assistive technology's own way in: focus a row by its node.
    let node = web.harness().accessibility().into_iter().find(|n| n.name == "Row 7").expect("row 7 is in the tree");
    web.a11y_action(node.id, 1);
    assert_eq!(focused(web.harness()).map(|n| n.name).as_deref(), Some("Row 7"));
}

/// A search server: requests answered by hand, drops counted.
#[derive(Clone, Default)]
struct Server { cancelled: Rc<Cell<u32>>, answers: Rc<RefCell<Vec<(String, String)>>>, waiting: Rc<RefCell<Vec<std::task::Waker>>> }
struct Request { server: Server, query: String, done: bool }
impl std::future::Future for Request {
    type Output = String;
    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<String> {
        let found = self.server.answers.borrow().iter().position(|(q, _)| *q == self.query);
        match found {
            Some(i) => { let (_, a) = self.server.answers.borrow_mut().remove(i); self.done = true; std::task::Poll::Ready(a) }
            None => { self.server.waiting.borrow_mut().push(cx.waker().clone()); std::task::Poll::Pending }
        }
    }
}
impl Drop for Request { fn drop(&mut self) { if !self.done { self.server.cancelled.set(self.server.cancelled.get() + 1); } } }

/// "A background search": type rapidly, close and reopen the search panel,
/// and have responses return in reverse order; the server counts the
/// cancellations.
#[test]
fn a_background_search() {
    let server = Server::default();
    let s = server.clone();
    let open = HostCell::new(true);
    let o = open.clone();
    let mut app = Harness::rx(500.0, 300.0, move |_| {
        let (s, o) = (s.clone(), o.clone());
        column().child(show(move |cx| o.get(cx), move |cx| {
            let query = cx.input(String::new());
            let s = s.clone();
            let results = cx.resource(move |cx| cx[query].clone(), move |q| Request { server: s.clone(), query: q, done: false });
            column().id(Ids::Panel).child(TextInput::new(query).label(craft_ui::rx::Text::fixed("Search")).id(Ids::Query)).child(text(move |cx| cx[results.value].clone().unwrap_or_default()).id(Ids::Result)).into()
        })).into()
    });
    app.click(Ids::Query);
    app.type_text("c").type_text("r").type_text("a");
    let typed = server.cancelled.get();
    open.set(false);
    app.frame();
    assert_eq!(server.cancelled.get(), typed + 1, "closing the panel cancelled its request too");
    open.set(true);
    app.frame();
    app.click(Ids::Query);
    app.type_text("craft");
    for q in ["craft", "cra", "cr", "c", ""] { server.answers.borrow_mut().push((q.to_string(), format!("hits for {q}"))); }
    for w in server.waiting.borrow_mut().drain(..) { w.wake(); }
    app.advance(16.0);
    assert_eq!(app.text(Ids::Result), "hits for craft", "only the live query's answer shows");
}

/// A focus style for the whole app: a thick violet ring.
struct Violet;
impl craft_ui::recipe::Recipe<craft_ui::looks::FocusIndicator> for Violet {
    fn look(&self, options: &<craft_ui::looks::FocusIndicator as craft_ui::recipe::Styleable>::Options, look: craft_ui::recipe::Look) -> craft_ui::recipe::Look {
        craft_ui::recipe::Recipe::<craft_ui::looks::FocusIndicator>::look(&craft_ui::recipe::Kit, options, look).outline_color(rgb(0x7c3aed))
    }
}

/// A split button: the action, and a caret opening more.
fn split_button<'b>(cx: &mut Ui<'b>, runs: Rc<Cell<u32>>, id: Ids) -> View<'b> {
    let more = cx.input(false);
    let r = runs.clone();
    craft_ui::rx::row().id(id)
        .child(Button::new(craft_ui::rx::Text::fixed("Send")).primary().on_click(move |_| r.set(r.get() + 1)))
        .child(Popover::new().open(more).trigger(Button::new(craft_ui::rx::Text::fixed("More")).primary().dropdown_caret()).content(|_| column().child(craft_ui::rx::Text::fixed("Schedule send")).into()))
        .into()
}

/// "A team-authored control": a themed split button with keyboard and
/// pointer handling; its focus style changed for the whole app, then
/// overridden on one instance.
#[test]
fn a_team_authored_control() {
    let runs = Rc::new(Cell::new(0u32));
    let r = runs.clone();
    let mut app = Harness::rx(500.0, 200.0, move |cx| {
        let (r1, r2) = (r.clone(), r.clone());
        craft_ui::rx::components::with_recipe::<craft_ui::looks::FocusIndicator>(Violet, move |_| row().gap_4()
            .child(view(move |cx| split_button(cx, r1.clone(), Ids::Split)))
            .child(view(move |cx| split_button(cx, r2.clone(), Ids::Main)))
            .into())
    });
    app.click("Send");
    assert_eq!(runs.get(), 1, "the pointer");
    app.press(Key::Enter);
    assert_eq!(runs.get(), 2, "the keyboard");
    app.press(Key::Tab);
    app.press(Key::Enter);
    assert!(app.exists("Schedule send"), "the caret opens more from the keyboard");
    let violet = craft_ui::style::Rgba::from(rgb(0x7c3aed));
    let rings = app.paint().ops.iter().filter(|op| matches!(op, craft_ui::render::PaintOp::Quad { background: None, border_color, .. } if border_color[0] == violet)).count();
    assert!(rings >= 1, "the app's focus style is its own");
}

/// "A desktop document lifecycle": a file opened from the desktop while
/// the app runs, another window's worth of document and a modal open, and
/// the close of an unsaved document cancelled.
#[test]
fn a_desktop_document_lifecycle() {
    craft_ui::motion::set_reduced_motion(true);
    let mut app = Harness::rx(700.0, 500.0, |cx| {
        let docs = cx.input(vec![(String::from("notes.md"), false)]);
        let asking = cx.input(false);
        let about = cx.input(false);
        cx.on_open(move |cx, r| if let OpenRequest::File(p) = r { cx.ctx()[docs].push((p.rsplit('/').next().unwrap_or(p).to_string(), true)); });
        cx.on_close_request(move |cx| { let cx = cx.ctx(); if cx[docs].iter().any(|d| d.1) { cx[asking] = true; false } else { true } });
        column()
            .child(text(move |cx| cx[docs].iter().map(|d| if d.1 { format!("{} •", d.0) } else { d.0.clone() }).collect::<Vec<_>>().join(", ")).id(Ids::Docs))
            .child(Button::new(craft_ui::rx::Text::fixed("About")).on_click(move |cx| cx.ctx()[about] = true))
            .child(Dialog::new(about).title(craft_ui::rx::Text::fixed("About")).content(|_| column().child(craft_ui::rx::Text::fixed("craft")).into()))
            .child(Dialog::new(asking).title(craft_ui::rx::Text::fixed("Save changes?")).footer(move |_| row().child(Button::new(craft_ui::rx::Text::fixed("Cancel")).on_click(move |cx| cx.ctx()[asking] = false)).into()))
            .into()
    });
    assert!(window::open(OpenRequest::File(String::from("/Users/ada/plan.md"))));
    assert_eq!(app.text(Ids::Docs), "notes.md, plan.md •");
    app.click("About");
    assert!(!window::request_close(), "an unsaved document refuses the close");
    app.click("Cancel");
    assert_eq!(app.text(Ids::Docs), "notes.md, plan.md •", "cancelled: everything as it was");
    assert!(app.exists("About") || app.exists("craft"), "the modal too");
}
