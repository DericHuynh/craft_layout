//! The structured mail client again, on the redesigned API (`src/v2.rs`):
//! one context, one keyed primitive, ViewModels as one `model!` cell. Same
//! flows and assertions as `mail.rs`'s `structured`.

use craft_reactive::{model, Input};
use mvvm_sim::v2::*;
use std::cell::RefCell;

#[derive(Clone, PartialEq, Debug)]
pub struct Message { pub id: u64, pub subject: String, pub read: bool }

pub struct Api { pub mailbox: RefCell<Vec<Message>>, pub sent: RefCell<Vec<(String, String)>>, pub calls: RefCell<u32> }
impl Api {
    pub async fn inbox(&self) -> Vec<Message> { *self.calls.borrow_mut() += 1; self.mailbox.borrow().clone() }
    pub async fn send(&self, to: String, body: String) -> Result<(), String> { if to.is_empty() { return Err("no recipient".into()) } self.sent.borrow_mut().push((to, body)); Ok(()) }
}
pub struct Deps { pub api: Api, pub user: RefCell<Option<String>>, pub draft: RefCell<Option<(String, String)>> }

// ---------------------------------------------------------- ViewModels

model! {
    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct Inbox: InboxFields { pub messages: Vec<Message>, pub loading: bool, pub unread_only: bool }
}

/// A ViewModel is its model's cell, with its methods on a thin handle.
#[derive(Clone, Copy)]
pub struct InboxVm<'b> { pub state: &'b Input<'static, Inbox>, deps: &'b Deps }

impl<'b> InboxVm<'b> {
    pub fn new(cx: &mut Ui<'b>, deps: &'b Deps) -> Self {
        let vm = InboxVm { state: cx.input(Inbox { loading: true, ..Default::default() }), deps };
        vm.reload(cx);
        vm
    }
    /// From setup or a handler alike: the context is the screen's.
    pub fn reload(self, cx: &mut Ui<'b>) {
        cx[self.state.loading()] = true;
        cx.task(self.deps.api.inbox(), move |cx, list| { cx[self.state.messages()] = list; cx[self.state.loading()] = false; });
    }
    pub fn shown(self, cx: &Reads) -> Vec<Message> {
        cx[self.state.messages()].iter().filter(|m| !cx[self.state.unread_only()] || !m.read).cloned().collect()
    }
    pub fn toggle(self, cx: &mut Ui<'b>) { let v = !cx[self.state.unread_only()]; cx[self.state.unread_only()] = v; }
    pub fn mark_read(self, cx: &mut Ui<'b>, id: u64) { if let Some(m) = cx[self.state.messages()].iter_mut().find(|m| m.id == id) { m.read = true } }
}

model! {
    #[derive(Clone, PartialEq, Debug, Default)]
    pub struct Compose: ComposeFields { pub to: String, pub body: String, pub error: Option<String> }
}

#[derive(Clone, Copy)]
pub struct ComposeVm<'b> { pub state: &'b Input<'static, Compose>, deps: &'b Deps }

impl<'b> ComposeVm<'b> {
    pub fn new(cx: &mut Ui<'b>, deps: &'b Deps) -> Self {
        let (to, body) = deps.draft.borrow().clone().unwrap_or_default();
        let state = cx.input(Compose { to, body, error: None });
        cx.effect(move |cx| (cx[state.to()].clone(), cx[state.body()].clone()), move |_, d| *deps.draft.borrow_mut() = Some(d));
        ComposeVm { state, deps }
    }
    pub fn can_send(self, cx: &Reads) -> bool { !cx[self.state.to()].is_empty() && !cx[self.state.body()].is_empty() }
    /// Sends, then `done` (the coordinator's) runs in this screen's scope.
    pub fn send(self, cx: &mut Ui<'b>, done: impl FnOnce(&mut Ui<'b>) + 'b) {
        let (to, body) = (cx[self.state.to()].clone(), cx[self.state.body()].clone());
        cx.task(self.deps.api.send(to, body), move |cx, res| match res {
            Ok(()) => { *self.deps.draft.borrow_mut() = None; done(cx) }
            Err(e) => cx[self.state.error()] = Some(e),
        });
    }
}

// --------------------------------------------------------- Coordinator

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Route { Login, Inbox, Message(u64) }

#[derive(Clone, Copy)]
pub struct Coordinator<'b> { pub route: &'b Input<'static, Route>, pub composing: &'b Input<'static, bool>, pub toast: &'b Input<'static, String>, pub deps: &'b Deps }

impl<'b> Coordinator<'b> {
    pub fn new(cx: &mut Ui<'b>, deps: &'b Deps) -> Self {
        let route = cx.input(if deps.user.borrow().is_some() { Route::Inbox } else { Route::Login });
        let composing = cx.input(false);
        let toast = cx.input(String::new());
        Coordinator { route, composing, toast, deps }
    }

    pub fn view(self) -> View<'b> {
        let c = self;
        column().id("app")
            .child(show(move |cx| cx[c.route] == Route::Login, move |cx| login_view(cx, c)))
            .child(show(move |cx| cx[c.route] == Route::Inbox, move |cx| { let vm = InboxVm::new(cx, c.deps); inbox_view(c, vm) }))
            // The payload comes with the branch.
            .child(when(move |cx| match cx[c.route] { Route::Message(id) => Some(id), _ => None }, move |r| message_view(c, r.item)))
            .child(show(move |cx| cx[c.composing], move |cx| { let vm = ComposeVm::new(cx, c.deps); compose_view(c, vm) }))
            .child(text(move |cx| cx[c.toast].clone()))
    }
}

fn login_view<'b>(cx: &mut Ui<'b>, c: Coordinator<'b>) -> View<'b> {
    let name = cx.input(String::new());
    column().id("login")
        .child(field(move |cx| cx[name].clone(), move |cx, s| cx[name] = s.into()).id("user"))
        .child(button("Log in").id("login-go").on_click(move |cx| { *c.deps.user.borrow_mut() = Some(cx[name].clone()); cx[c.route] = Route::Inbox }))
}

fn inbox_view<'b>(c: Coordinator<'b>, vm: InboxVm<'b>) -> View<'b> {
    column().id("inbox")
        .child(show(move |cx| cx[vm.state.loading()], |_| label("Loading…")))
        .child(button("Unread only").id("filter").on_click(move |cx| vm.toggle(cx)))
        .child(button("Refresh").id("refresh").on_click(move |cx| vm.reload(cx)))
        .child(button("Compose").id("compose").on_click(move |cx| cx[c.composing] = true))
        // Rows get their message: no lookup by id.
        .child(each(move |cx| vm.shown(cx), |m| m.id, move |Row { cx, item: m }| {
            let id = cx[m].id;
            row().id(format!("msg-{id}"))
                .child(text(move |cx| { let m = &cx[m]; if m.read { m.subject.clone() } else { format!("* {}", m.subject) } }))
                .on_click(move |cx| { let id = cx[m].id; vm.mark_read(cx, id); cx[c.route] = Route::Message(id) })
        }))
}


fn message_view<'b>(c: Coordinator<'b>, id: &'b Input<'static, u64>) -> View<'b> {
    column().id("message")
        .child(text(move |cx| format!("Message {}", cx[id])))
        .child(button("Back").id("back").on_click(move |cx| cx[c.route] = Route::Inbox))
}

fn compose_view<'b>(c: Coordinator<'b>, vm: ComposeVm<'b>) -> View<'b> {
    column().id("compose-sheet")
        .child(field(move |cx| cx[vm.state.to()].clone(), move |cx, s| cx[vm.state.to()] = s.into()).id("to"))
        .child(field(move |cx| cx[vm.state.body()].clone(), move |cx, s| cx[vm.state.body()] = s.into()).id("body"))
        .child(column().id("state").child(text(move |cx| if vm.can_send(cx) { "ready".into() } else { "incomplete".into() })))
        // The send's completion runs in the sheet's scope; closing the
        // sheet before it lands cancels it.
        .child(button("Send").id("send").on_click(move |cx| vm.send(cx, move |cx| { cx[c.toast] = "Sent".into(); cx[c.composing] = false })))
        .child(button("Close").id("close").on_click(move |cx| cx[c.composing] = false))
}

fn deps() -> &'static Deps {
    let m = |id, s: &str| Message { id, subject: s.into(), read: false };
    Box::leak(Box::new(Deps {
        api: Api { mailbox: RefCell::new(vec![m(1, "Engines"), m(2, "Compilers"), m(3, "Goto")]), sent: RefCell::new(vec![]), calls: RefCell::new(0) },
        user: RefCell::new(None), draft: RefCell::new(None),
    }))
}

#[test]
fn the_same_flow_on_the_redesigned_api() {
    let d = deps();
    run(move |cx| { let c = Coordinator::new(cx, d); c.view() });
    type_into("user", "ada");
    click("login-go");
    settle();
    assert_eq!(text_of("inbox"), "Unread only Refresh Compose * Engines * Compilers * Goto");
    click("msg-2");
    assert_eq!(text_of("message"), "Message 2 Back");
    assert!(!exists("inbox"));
    click("back");
    settle();
    click("refresh");
    settle();
    assert_eq!(*d.api.calls.borrow(), 3, "opened twice, refreshed once");
    click("filter");
    click("compose");
    type_into("to", "grace");
    type_into("body", "hi");
    assert_eq!(text_of("state"), "ready");
    click("close");
    click("compose");
    assert_eq!(text_of("to"), "grace", "the draft survived");
    click("send");
    settle();
    assert!(!exists("compose-sheet"));
    assert_eq!(d.api.sent.borrow().len(), 1);
}

#[test]
fn screens_still_free_themselves() {
    let d = deps();
    *d.user.borrow_mut() = Some("ada".into());
    run(move |cx| { let c = Coordinator::new(cx, d); c.view() });
    settle();
    let base = live_nodes();
    for _ in 0..50 { click("msg-1"); click("back"); settle(); }
    assert_eq!(live_nodes(), base);
}
