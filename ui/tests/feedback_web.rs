//! The developer-feedback workbook's "Web and interoperability" rows
//! (sheet rows 100 to 108), each its row's "Suggested test" where it
//! applies to craft_ui, which draws its own UI to a canvas (no DOM, no
//! server rendering). `FEEDBACK.md` lists every row, with those out of
//! scope and why.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::rx::components::{Button, Switch, with_recipe};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::recipe::{Kit, Look, Recipe};
use craft_ui::looks;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Panel, Save, Special, Plain, Query, Result, Status }
impl Names<kind::Id> for Ids {}

/// Sheet row 100, "Retain the productivity of existing web UI skills": a
/// settings panel written the way a Tailwind and React developer would
/// (utility names, a flex column, familiar controls), its button calling a
/// Rust function.
#[test]
fn row100_a_settings_panel_in_familiar_utility_names() {
    fn save_settings(dark: bool, name: &str) -> String { format!("saved {name} (dark {dark})") }
    let mut app = Harness::rx(500.0, 400.0, |cx| {
        let dark = cx.input(false);
        let name = cx.input(String::from("Ada"));
        let status = cx.input(String::new());
        column().id(Ids::Panel).p_6().gap_4().rounded_xl().border_1().shadow_md().max_w(px(420.0))
            .child(label(craft_ui::rx::Text::fixed("Settings")).text_xl().font_semibold())
            .child(TextInput::new(name).label(craft_ui::rx::Text::fixed("Display name")))
            .child(Switch::new(dark).label(craft_ui::rx::Text::fixed("Dark mode")))
            .child(Button::new(craft_ui::rx::Text::fixed("Save")).primary().id(Ids::Save).on_click(move |cx| { let cx = cx.ctx(); cx[status] = save_settings(cx[dark], &cx[name]); }))
            .child(text(move |cx| cx[status].clone()).id(Ids::Status).text_sm())
            .into()
    });
    app.click("Dark mode").click(Ids::Save);
    assert_eq!(app.text(Ids::Status), "saved Ada (dark true)");
    let panel = app.bounds(Ids::Panel);
    assert!(panel.width <= 420.5, "max-w applies: {panel:?}");
}

/// A design system's buttons: an outline of the brand color.
struct Brand;
impl Recipe<looks::Button> for Brand {
    fn look(&self, options: &looks::ButtonOptions, look: Look) -> Look {
        Recipe::<looks::Button>::look(&Kit, options, look).bg(rgb(0x0f766e))
    }
}

/// Sheet row 105, "Allow stylesheets, tooling and local exceptions to
/// coexist": a reusable control styled by the design system's recipe,
/// overridden for one instance; the inspector shows which layer set the
/// final color: the recipe for the plain one, the local exception, with
/// its file and line, for the other.
#[test]
fn row105_the_inspector_says_where_the_final_color_came_from() {
    let app = Harness::rx(500.0, 200.0, |_| with_recipe::<looks::Button>(Brand, |_| row().gap_2()
        .child(Button::new(craft_ui::rx::Text::fixed("Plain")).id(Ids::Plain))
        .child(Button::new(craft_ui::rx::Text::fixed("Special")).id(Ids::Special).bg(rgb(0xb91c1c)))
        .into()));
    let plain = app.inspect(Ids::Plain);
    let special = app.inspect(Ids::Special);
    let layers = |report: &str| report.lines().find(|l| l.contains("layers (later win)")).unwrap_or_default().to_string();
    let (plain, special) = (layers(&plain), layers(&special));
    assert!(plain.contains("recipe (provided) for craft_ui::looks::Button {") && plain.contains("bg"), "the plain one's color is the recipe's: {plain}");
    let inline = special.split(';').find(|l| l.contains("inline at")).unwrap_or_default();
    assert!(inline.contains(file!()) && inline.contains("bg"), "the exception's color is set inline, here: {special}");
    let plain_inline = plain.split(';').find(|l| l.contains("inline at")).unwrap_or_default();
    assert!(!plain_inline.contains("bg"), "the plain one sets no color of its own: {plain}");
}

/// A server that answers by hand: each request counts while it is being
/// served, and counts as cancelled when its future is dropped unanswered.
#[derive(Clone, Default)]
struct Server { cancelled: Rc<Cell<u32>>, served: Rc<Cell<u32>>, answers: Rc<std::cell::RefCell<Vec<(String, String)>>>, waiting: Rc<std::cell::RefCell<Vec<std::task::Waker>>> }

impl Server {
    /// Answers `query`, waking whoever waits on it.
    fn answer(&self, query: &str, text: &str) {
        self.answers.borrow_mut().push((query.to_string(), text.to_string()));
        for w in self.waiting.borrow_mut().drain(..) { w.wake(); }
    }
}

struct Request { server: Server, query: String, done: bool }
impl std::future::Future for Request {
    type Output = String;
    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<String> {
        let found = self.server.answers.borrow().iter().position(|(q, _)| *q == self.query);
        match found {
            Some(i) => { let (_, a) = self.server.answers.borrow_mut().remove(i); self.done = true; self.server.served.set(self.server.served.get() + 1); std::task::Poll::Ready(a) }
            None => { self.server.waiting.borrow_mut().push(cx.waker().clone()); std::task::Poll::Pending }
        }
    }
}
impl Drop for Request {
    fn drop(&mut self) { if !self.done { self.server.cancelled.set(self.server.cancelled.get() + 1); } }
}

/// Sheet row 107, "Distinguish cancelling a request from hiding its stale
/// result": typing fast starts a request per keystroke; each newer one
/// cancels the one in flight (the server sees the drop), and answers that
/// come back out of order never replace a newer result.
#[test]
fn row107_newer_queries_cancel_older_ones_and_stale_answers_never_land() {
    let server = Server::default();
    let s = server.clone();
    let mut app = Harness::rx(500.0, 300.0, move |cx| {
        let query = cx.input(String::new());
        let s = s.clone();
        let results = cx.resource(move |cx| cx[query].clone(), move |q| Request { server: s.clone(), query: q, done: false });
        column()
            .child(TextInput::new(query).label(craft_ui::rx::Text::fixed("Search")).id(Ids::Query))
            .child(text(move |cx| cx[results.value].clone().unwrap_or_default()).id(Ids::Result))
            .into()
    });
    app.click(Ids::Query);
    app.type_text("r").type_text("u").type_text("s").type_text("t");
    assert_eq!(server.cancelled.get(), 4, "each keystroke cancelled the request before it (the first, empty one too)");
    // The answers come back newest first: the older ones are gone.
    for q in ["rust", "rus", "ru", "r"] { server.answer(q, &format!("results for {q}")); }
    app.advance(16.0);
    assert_eq!(app.text(Ids::Result), "results for rust");
    assert_eq!(server.served.get(), 1, "only the live request was served");
    app.advance(16.0);
    assert_eq!(app.text(Ids::Result), "results for rust", "stale answers never replace it");
}

/// The domain, shared by the UI and its server: one type, one rule.
mod domain {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct OrderId(pub u32);
    impl OrderId {
        pub fn parse(text: &str) -> Result<OrderId, String> {
            text.strip_prefix("ORD-").and_then(|n| n.parse().ok()).map(OrderId).ok_or_else(|| format!("{text:?} is not an order id"))
        }
    }
    /// The server's handler takes the same type.
    pub fn server_lookup(id: OrderId) -> String { format!("order {} shipped", id.0) }
}

/// Sheet row 101, "Keep interface and server domain types aligned": the
/// UI validates with the domain type the server takes, so renaming or
/// changing it is one compile across both, and the UI and the server
/// accept the same inputs.
#[test]
fn row101_the_ui_and_the_server_share_one_domain_type() {
    use domain::{OrderId, server_lookup};
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let input = cx.input(String::new());
        column()
            .child(TextInput::new(input).label(craft_ui::rx::Text::fixed("Order")).id(Ids::Query))
            .child(text(move |cx| match OrderId::parse(&cx[input]) { Ok(id) => server_lookup(id), Err(e) => e }).id(Ids::Result))
            .into()
    });
    app.click(Ids::Query).type_text("ORD-42");
    assert_eq!(app.text(Ids::Result), "order 42 shipped");
    assert_eq!(OrderId::parse("42").is_err(), true, "the server rejects what the UI rejects");
}
