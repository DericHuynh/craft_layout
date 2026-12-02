//! A mail client, written twice against the stand-in:
//!
//! - `structured`: Model (services, plain Rust), ViewModels as structs of
//!   cells with methods (unit-tested without any view), Views that only
//!   bind, and a Coordinator that owns navigation and makes each screen's
//!   ViewModel in the screen's scope.
//! - `light`: state in the view's own scope, a route enum switched by a
//!   `show` per screen, services found by context.

use mvvm_sim::*;
use std::cell::RefCell;

// ---------------------------------------------------------------- Model

#[derive(Clone, PartialEq, Debug)]
pub struct Message { pub id: u64, pub from: String, pub subject: String, pub body: String, pub read: bool }

/// The mail server. Async, like a real one; answers at once here.
pub struct Api { pub mailbox: RefCell<Vec<Message>>, pub sent: RefCell<Vec<(String, String)>>, pub calls: RefCell<u32> }
impl Api {
    pub fn new() -> Self {
        let m = |id, from: &str, subject: &str| Message { id, from: from.into(), subject: subject.into(), body: format!("Body of {subject}"), read: false };
        Api { mailbox: RefCell::new(vec![m(1, "ada", "Engines"), m(2, "grace", "Compilers"), m(3, "edsger", "Goto")]), sent: RefCell::new(vec![]), calls: RefCell::new(0) }
    }
    pub async fn inbox(&self) -> Vec<Message> { *self.calls.borrow_mut() += 1; self.mailbox.borrow().clone() }
    pub async fn mark_read(&self, id: u64) { for m in self.mailbox.borrow_mut().iter_mut() { if m.id == id { m.read = true } } }
    pub async fn send(&self, to: String, body: String) -> Result<(), String> {
        if to.is_empty() { return Err("no recipient".into()) }
        self.sent.borrow_mut().push((to, body)); Ok(())
    }
}

pub struct Session { pub user: RefCell<Option<String>> }
/// Drafts that survive closing the composer.
pub struct Drafts { pub saved: RefCell<Option<(String, String)>> }

/// Everything the app depends on: made once by the host, borrowed by all.
pub struct Services { pub api: Api, pub session: Session, pub drafts: Drafts }
impl Services {
    pub fn new() -> Self { Services { api: Api::new(), session: Session { user: RefCell::new(None) }, drafts: Drafts { saved: RefCell::new(None) } } }
}

// ------------------------------------------------------- structured MVVM

pub mod structured {
    use super::*;
    use craft_reactive::Input;

    type In<'b, T> = &'b Input<'static, T>;

    // ---- ViewModels: cells plus methods. No views in here.

    pub struct InboxVm<'b> {
        pub messages: In<'b, Vec<Message>>,
        pub loading: In<'b, bool>,
        pub filter_unread: In<'b, bool>,
        pub shown: &'b craft_reactive::Derived<'static, Vec<u64>>,
        api: &'b Api,
    }

    impl<'b> InboxVm<'b> {
        pub fn new(cx: &mut Ui<'b>, api: &'b Api) -> &'b Self {
            // FRICTION: the element type must be named for the rules below to infer.
            let messages = cx.input(Vec::<Message>::new());
            let loading = cx.input(true);
            let filter_unread = cx.input(false);
            let shown = cx.derive(move |cx| cx[messages].iter().filter(|m| !cx[filter_unread] || !m.read).map(|m| m.id).collect());
            let vm = cx.alloc(InboxVm { messages, loading, filter_unread, shown, api });
            vm.reload(cx);
            vm
        }
        /// Starts a fetch owned by the screen: cancelled if it closes.
        pub fn reload(&'b self, cx: &mut Ui<'b>) {
            cx.write()[self.loading] = true;
            cx.task(self.api.inbox(), move |cx, list| { cx[self.messages] = list; cx[self.loading] = false; });
        }
        pub fn subject(&self, cx: &Ctx, id: u64) -> String {
            cx[self.messages].iter().find(|m| m.id == id).map(|m| if m.read { m.subject.clone() } else { format!("* {}", m.subject) }).unwrap_or_default()
        }
        pub fn toggle_filter(&self, cx: &mut Ctx) { cx[self.filter_unread] = !cx[self.filter_unread]; }
        pub fn mark_read(&self, cx: &mut Ctx, id: u64) {
            if let Some(m) = cx[self.messages].iter_mut().find(|m| m.id == id) { m.read = true; }
        }
    }

    pub struct ComposeVm<'b> {
        pub to: In<'b, String>,
        pub body: In<'b, String>,
        pub error: In<'b, Option<String>>,
        pub can_send: &'b craft_reactive::Derived<'static, bool>,
        services: &'b Services,
    }

    impl<'b> ComposeVm<'b> {
        pub fn new(cx: &mut Ui<'b>, services: &'b Services) -> &'b Self {
            let (to0, body0) = services.drafts.saved.borrow().clone().unwrap_or_default();
            let to = cx.input(to0);
            let body = cx.input(body0);
            let error = cx.input(None);
            let can_send = cx.derive(move |cx| !cx[to].is_empty() && !cx[body].is_empty());
            let vm = cx.alloc(ComposeVm { to, body, error, can_send, services });
            // Saved as the user types; kept when the sheet closes.
            cx.effect(move |cx| (cx[to].clone(), cx[body].clone()), move |_, draft| *services.drafts.saved.borrow_mut() = Some(draft));
            vm
        }
        pub fn draft(&self, cx: &Ctx) -> (String, String) { (cx[self.to].clone(), cx[self.body].clone()) }
    }

    // ---- Coordinator: owns navigation and screen lifetimes.

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub enum Route { Login, Inbox, Message(u64) }

    pub struct Coordinator<'b> {
        pub route: In<'b, Route>,
        pub composing: In<'b, bool>,
        pub services: &'b Services,
        /// Work started by handlers, which have no scope of their own.
        pub outbox: In<'b, Option<(String, String)>>,
        pub toast: In<'b, Option<String>>,
    }

    impl<'b> Coordinator<'b> {
        pub fn new(cx: &mut Ui<'b>, services: &'b Services) -> &'b Self {
            let route = cx.input(if services.session.user.borrow().is_some() { Route::Inbox } else { Route::Login });
            // FRICTION: `cx.alloc(Coordinator { composing: cx.input(..) })`
            // borrows `cx` twice; every cell goes into a local first.
            let (composing, outbox, toast) = (cx.input(false), cx.input(None), cx.input(None));
            let c = cx.alloc(Coordinator { route, composing, services, outbox, toast });
            let this = cx.this();
            // Sending runs here, in the app scope: an effect turns the
            // outbox request into a task. (See ComposeVm::draft.)
            let outbox = c.outbox;
            cx.effect(move |cx| cx[outbox].clone(), move |cx, req| if let Some((to, body)) = req {
                // ESCAPE HATCH: an effect gets `&mut Ctx`, not its scope, so
                // it cannot start a task its scope owns. It opens a child
                // scope of the app to own one (`scope_in`), which then lives
                // as long as the app: re-entering a scope is missing.
                cx.scope_in(this, |s| s.task(services.api.send(to, body), move |cx, res| {
                    cx[c.toast] = Some(match res { Ok(()) => "Sent".into(), Err(e) => e });
                    if cx[c.toast].as_deref() == Some("Sent") { cx[c.composing] = false; *services.drafts.saved.borrow_mut() = None; }
                }));
            });
            c
        }
        pub fn log_in(&self, cx: &mut Ctx, user: &str) { *self.services.session.user.borrow_mut() = Some(user.into()); cx[self.route] = Route::Inbox; }
        pub fn open(&self, cx: &mut Ctx, id: u64) { cx[self.route] = Route::Message(id); }
        pub fn back(&self, cx: &mut Ctx) { cx[self.route] = Route::Inbox; }
        pub fn compose(&self, cx: &mut Ctx) { cx[self.composing] = true; }
        pub fn close_compose(&self, cx: &mut Ctx) { cx[self.composing] = false; }
        pub fn send(&self, cx: &mut Ctx, draft: (String, String)) { cx[self.outbox] = Some(draft); }

        /// The screens. Each `show` is a child scope: its ViewModel is made
        /// there and goes when the route changes.
        pub fn view(&'b self) -> View<'b> {
            let c = self;
            column().id("app")
                .child(show(move |cx| cx[c.route] == Route::Login, move |cx| login_view(c, cx)))
                .child(show(move |cx| cx[c.route] == Route::Inbox, move |cx| { let vm = InboxVm::new(cx, &c.services.api); inbox_view(c, vm) }))
                // ESCAPE HATCH: the branch condition cannot hand the branch
                // its payload; the branch reads the route again.
                .child(show(move |cx| matches!(cx[c.route], Route::Message(_)), move |cx| {
                    let Route::Message(id) = cx.cx()[c.route] else { return View::Empty };
                    message_view(c, id)
                }))
                .child(show(move |cx| cx[c.composing], move |cx| { let vm = ComposeVm::new(cx, c.services); compose_view(c, vm) }))
                .child(text(move |cx| cx[c.toast].clone().unwrap_or_default()))
        }
    }

    // ---- Views: bind to a ViewModel, call the coordinator. Style A.

    fn login_view<'b>(c: &'b Coordinator<'b>, cx: &mut Ui<'b>) -> View<'b> {
        let name = cx.input(String::new());
        column().id("login")
            .child(field(move |cx| cx[name].clone(), move |cx, s| cx[name] = s.into()).id("user"))
            .child(button("Log in").id("login-go").on_click(move |cx| { let n = cx[name].clone(); c.log_in(cx, &n) }))
    }

    fn inbox_view<'b>(c: &'b Coordinator<'b>, vm: &'b InboxVm<'b>) -> View<'b> {
        column().id("inbox")
            .child(show(move |cx| cx[vm.loading], |_| label("Loading…")))
            .child(button("Unread only").id("filter").on_click(move |cx| vm.toggle_filter(cx)))
            .child(button("Compose").id("compose").on_click(move |cx| c.compose(cx)))
            .child(each(move |cx| cx[vm.shown].clone(), move |_, id| {
                row().id(format!("msg-{id}"))
                    .child(text(move |cx| vm.subject(cx, id)))
                    .on_click(move |cx| { vm.mark_read(cx, id); c.open(cx, id) })
            }))
    }

    fn message_view<'b>(c: &'b Coordinator<'b>, id: u64) -> View<'b> {
        column().id("message")
            .child(label(&format!("Message {id}")))
            .child(button("Back").id("back").on_click(move |cx| c.back(cx)))
    }

    fn compose_view<'b>(c: &'b Coordinator<'b>, vm: &'b ComposeVm<'b>) -> View<'b> {
        column().id("compose-sheet")
            .child(field(move |cx| cx[vm.to].clone(), move |cx, s| cx[vm.to] = s.into()).id("to"))
            .child(field(move |cx| cx[vm.body].clone(), move |cx, s| cx[vm.body] = s.into()).id("body"))
            .child(text(move |cx| if cx[vm.can_send] { "ready".into() } else { "incomplete".into() }).into_id("state"))
            .child(button("Send").id("send").on_click(move |cx| { let d = vm.draft(cx); c.send(cx, d) }))
            .child(button("Close").id("close").on_click(move |cx| c.close_compose(cx)))
    }

    trait IntoId<'b> { fn into_id(self, id: &str) -> View<'b>; }
    impl<'b> IntoId<'b> for View<'b> { fn into_id(self, id: &str) -> View<'b> { column().id(id).child(self) } }

    pub fn app(services: &'static Services) {
        run(move |cx| { let c = Coordinator::new(cx, services); let v = c.view(); cx.add(v); });
    }
}

// ------------------------------------------------------------- light

pub mod light {
    use super::*;

    #[derive(Clone, Copy, PartialEq)]
    enum Route { Inbox, Message(u64) }

    /// Style B throughout; services found by type.
    pub fn app(services: &'static Services) {
        run(move |cx| {
            cx.provide(services);
            let route = cx.input(Route::Inbox);
            // ESCAPE HATCH: a child component needs `route`; with style B and
            // no props struct, every component takes it as a parameter.
            cx.add(column().id("app")
                .child(show(move |cx| cx[route] == Route::Inbox, move |cx| { inbox(cx, route); View::Empty }))
                .child(show(move |cx| matches!(cx[route], Route::Message(_)), move |cx| {
                    let Route::Message(id) = cx.cx()[route] else { return View::Empty };
                    cx.add(column().id("message").child(label(&format!("Message {id}")))
                        .child(button("Back").id("back").on_click(move |cx| cx[route] = Route::Inbox)));
                    View::Empty
                })));
        });
    }

    fn inbox<'b>(cx: &mut Ui<'b>, route: &'b craft_reactive::Input<'static, Route>) {
        let services: &&Services = cx.use_ctx::<&'static Services>();
        let messages = cx.input(Vec::<Message>::new());
        cx.task(services.api.inbox(), move |cx, list| cx[messages] = list);
        cx.add(column().id("inbox").child(each(move |cx| cx[messages].iter().map(|m| m.id).collect(), move |_, id| {
            row().id(format!("msg-{id}"))
                .child(text(move |cx| cx[messages].iter().find(|m| m.id == id).map(|m| m.subject.clone()).unwrap_or_default()))
                .on_click(move |cx| cx[route] = Route::Message(id))
        })));
    }
}

// ------------------------------------------------------------- tests

fn services() -> &'static Services { Box::leak(Box::new(Services::new())) }

#[test]
fn structured_flow() {
    let s = services();
    structured::app(s);
    type_into("user", "ada");
    click("login-go");
    settle();
    assert_eq!(text_of("inbox"), "Unread only Compose * Engines * Compilers * Goto");
    click("msg-2");
    assert!(exists("message") && !exists("inbox"), "the inbox screen and its ViewModel went");
    click("back");
    settle();
    assert_eq!(*s.api.calls.borrow(), 2, "a new inbox screen fetches again");
    click("compose");
    type_into("to", "grace");
    type_into("body", "hi");
    assert_eq!(text_of("state"), "ready");
    click("close");
    click("compose");
    assert_eq!(text_of("to"), "grace", "the draft survived closing the sheet");
    click("send");
    settle();
    assert!(!exists("compose-sheet"));
    assert_eq!(s.api.sent.borrow().len(), 1);
}

#[test]
fn a_view_model_is_tested_without_views() {
    let s = services();
    // ESCAPE HATCH: a ViewModel needs a scope (`Ui`) to be made in, so a
    // unit test still runs an app; there is no bare test scope.
    let out = std::rc::Rc::new(RefCell::new(String::new()));
    let o = out.clone();
    run(move |cx| {
        let vm = structured::InboxVm::new(cx, &s.api);
        cx.effect(move |cx| (cx[vm.shown].clone(), vm.subject(cx, 1)), move |_, v| *o.borrow_mut() = format!("{v:?}"));
        // ESCAPE HATCH: driving the ViewModel needs `&mut Ctx`, which only
        // handlers get; a test reaches it through a fake element.
        cx.add(button("t").id("toggle").on_click(move |cx| vm.toggle_filter(cx)));
        cx.add(button("r").id("read1").on_click(move |cx| vm.mark_read(cx, 1)));
    });
    settle();
    assert_eq!(*out.borrow(), r#"([1, 2, 3], "* Engines")"#);
    click("read1");
    click("toggle");
    assert_eq!(*out.borrow(), r#"([2, 3], "Engines")"#);
}

#[test]
fn light_flow() {
    let s = services();
    light::app(s);
    settle();
    assert_eq!(text_of("inbox"), "Engines Compilers Goto");
    click("msg-3");
    assert!(exists("message") && !exists("inbox"));
    click("back");
    assert!(exists("inbox"));
}

#[test]
fn closing_screens_frees_them() {
    let s = services();
    structured::app(s);
    type_into("user", "ada");
    click("login-go");
    settle();
    let base = live_nodes();
    for _ in 0..50 { click("msg-1"); click("back"); settle(); }
    assert_eq!(live_nodes(), base, "no screen leaks its elements");
}
