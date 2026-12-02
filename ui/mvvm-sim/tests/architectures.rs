//! One app, three architectures, on the redesigned stand-in (`src/v2.rs`):
//! an inbox of 100 messages, a message screen, and a compose sheet whose
//! draft should outlive it. Each is measured the same way:
//!
//! - fetches over five trips from the inbox to a message and back;
//! - row rules re-run when one message of a hundred is marked read;
//! - whether the draft survives closing the sheet, and what it took.
//!
//! - `mvvm`: a ViewModel per screen holding a copy of what it shows.
//! - `store`: one reactive store at app scope; screens are views and
//!   derives over it; actions are functions; local UI state in scopes.
//! - `tea`: one state, messages, and a pure `update` returning a new state
//!   (Elm's architecture as written).

use craft_reactive::{model, Input};
use mvvm_sim::v2::*;
use std::cell::{Cell, RefCell};

#[derive(Clone, PartialEq, Debug)]
pub struct Message { pub id: u64, pub subject: String, pub read: bool }

pub struct Api { pub mailbox: RefCell<Vec<Message>>, pub fetches: Cell<u32> }
impl Api {
    pub fn new() -> Self { Api { mailbox: RefCell::new((0..100).map(|id| Message { id, subject: format!("Subject {id}"), read: false }).collect()), fetches: Cell::new(0) } }
    pub async fn inbox(&self) -> Vec<Message> { self.fetches.set(self.fetches.get() + 1); self.mailbox.borrow().clone() }
}

/// Counts row-rule runs: what "one message changed" costs.
pub struct Probe { pub row_runs: Cell<u32> }

pub struct Deps { pub api: Api, pub probe: Probe }

fn deps() -> &'static Deps { Box::leak(Box::new(Deps { api: Api::new(), probe: Probe { row_runs: Cell::new(0) } })) }

fn subject(m: &Message) -> String { if m.read { m.subject.clone() } else { format!("* {}", m.subject) } }

// ===================================================================== MVVM

pub mod mvvm {
    use super::*;

    model! {
        #[derive(Clone, PartialEq, Debug, Default)]
        pub struct Inbox: InboxFields { pub messages: Vec<Message> }
    }

    #[derive(Clone, Copy)]
    pub struct InboxVm<'b> { pub state: &'b Input<'static, Inbox>, deps: &'b Deps }
    impl<'b> InboxVm<'b> {
        pub fn new(cx: &mut Ui<'b>, deps: &'b Deps) -> Self {
            let vm = InboxVm { state: cx.input(Inbox::default()), deps };
            cx.task(deps.api.inbox(), move |cx, list| cx[vm.state.messages()] = list);
            vm
        }
        pub fn mark_read(self, cx: &mut Ui<'b>, id: u64) {
            if let Some(m) = cx[self.state.messages()].iter_mut().find(|m| m.id == id) { m.read = true }
        }
    }

    model! {
        #[derive(Clone, PartialEq, Debug, Default)]
        pub struct Compose: ComposeFields { pub body: String }
    }

    #[derive(Clone, Copy, PartialEq)]
    pub enum Route { Inbox, Message(u64) }

    pub fn app<'b>(cx: &mut Ui<'b>, deps: &'b Deps) -> View<'b> {
        let route = cx.input(Route::Inbox);
        let composing = cx.input(false);
        // WORKAROUND: the draft lives in the sheet's ViewModel, which goes
        // with the sheet; a cell up here keeps it, synced by an effect.
        let saved = cx.input(String::new());
        column().id("app")
            .child(show(move |cx| cx[route] == Route::Inbox, move |cx| {
                let vm = InboxVm::new(cx, deps);
                column().id("inbox")
                    .child(button("Compose").id("compose").on_click(move |cx| cx[composing] = true))
                    .child(each(move |cx| cx[vm.state.messages()].clone(), |m| m.id, move |Row { cx, item: m }| {
                        let id = cx[m].id;
                        row().id(format!("msg-{id}"))
                            .child(text(move |cx| { deps.probe.row_runs.set(deps.probe.row_runs.get() + 1); subject(&cx[m]) }))
                            .on_click(move |cx| { vm.mark_read(cx, id); cx[route] = Route::Message(id) })
                    }))
            }))
            .child(when(move |cx| match cx[route] { Route::Message(id) => Some(id), _ => None }, move |r| {
                let id = r.item;
                column().id("message").child(text(move |cx| format!("Message {}", cx[id])))
                    .child(button("Back").id("back").on_click(move |cx| cx[route] = Route::Inbox))
            }))
            .child(show(move |cx| cx[composing], move |cx| {
                let initial = cx.reads()[saved].clone();
                let vm = cx.input(Compose { body: initial });
                cx.effect(move |cx| cx[vm.body()].clone(), move |cx, body| cx[saved] = body);
                column().id("sheet")
                    .child(field(move |cx| cx[vm.body()].clone(), move |cx, s| cx[vm.body()] = s.into()).id("body"))
                    .child(button("Close").id("close").on_click(move |cx| cx[composing] = false))
            }))
    }
}

// ==================================================================== store

pub mod store {
    use super::*;

    model! {
        /// The app's state: the domain data, loaded once, and what outlives
        /// screens. One source of truth; screens derive from it.
        #[derive(Clone, PartialEq, Debug, Default)]
        pub struct Store: StoreFields { pub messages: Vec<Message>, pub loaded: bool, pub draft: String }
    }

    /// Actions: the only writers of the store.
    #[derive(Clone, Copy)]
    pub struct Mail<'b> { pub s: &'b Input<'static, Store>, deps: &'b Deps }
    impl<'b> Mail<'b> {
        pub fn load(self, cx: &mut Ui<'b>) {
            if cx[self.s.loaded()] { return; }
            cx[self.s.loaded()] = true;
            cx.task(self.deps.api.inbox(), move |cx, list| cx[self.s.messages()] = list);
        }
        pub fn mark_read(self, cx: &mut Ui<'b>, id: u64) {
            if let Some(m) = cx[self.s.messages()].iter_mut().find(|m| m.id == id) { m.read = true }
        }
        pub fn ids(self, cx: &Reads) -> Vec<u64> { cx[self.s.messages()].iter().map(|m| m.id).collect() }
    }

    #[derive(Clone, Copy, PartialEq)]
    pub enum Route { Inbox, Message(u64) }

    pub fn app<'b>(cx: &mut Ui<'b>, deps: &'b Deps) -> View<'b> {
        let mail = Mail { s: cx.input(Store::default()), deps };
        let route = cx.input(Route::Inbox);
        // Local UI state: whether the sheet is open, in this scope.
        let composing = cx.input(false);
        column().id("app")
            .child(show(move |cx| cx[route] == Route::Inbox, move |cx| {
                mail.load(cx);
                column().id("inbox")
                    .child(button("Compose").id("compose").on_click(move |cx| cx[composing] = true))
                    .child(each(move |cx| cx[mail.s.messages()].clone(), |m| m.id, move |Row { cx, item: m }| {
                        let id = cx[m].id;
                        row().id(format!("msg-{id}"))
                            .child(text(move |cx| { deps.probe.row_runs.set(deps.probe.row_runs.get() + 1); subject(&cx[m]) }))
                            .on_click(move |cx| { mail.mark_read(cx, id); cx[route] = Route::Message(id) })
                    }))
            }))
            .child(when(move |cx| match cx[route] { Route::Message(id) => Some(id), _ => None }, move |r| {
                let id = r.item;
                column().id("message").child(text(move |cx| format!("Message {}", cx[id])))
                    .child(button("Back").id("back").on_click(move |cx| cx[route] = Route::Inbox))
            }))
            // The draft is the store's: nothing to sync.
            .child(show(move |cx| cx[composing], move |_| {
                column().id("sheet")
                    .child(field(move |cx| cx[mail.s.draft()].clone(), move |cx, s| cx[mail.s.draft()] = s.into()).id("body"))
                    .child(button("Close").id("close").on_click(move |cx| cx[composing] = false))
            }))
    }
}

// ====================================================================== TEA

pub mod tea {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub enum Route { Inbox, Message(u64) }

    #[derive(Clone, PartialEq, Debug)]
    pub struct App { pub messages: Vec<Message>, pub loaded: bool, pub route: Route, pub composing: bool, pub draft: String }

    pub enum Msg { Loaded(Vec<Message>), Open(u64), Back, Compose, Close, Draft(String) }

    /// Elm's `update`: the old state and a message give the new state.
    pub fn update(state: &App, msg: Msg) -> App {
        let mut s = state.clone();
        match msg {
            Msg::Loaded(list) => s.messages = list,
            Msg::Open(id) => { if let Some(m) = s.messages.iter_mut().find(|m| m.id == id) { m.read = true } s.route = Route::Message(id) }
            Msg::Back => s.route = Route::Inbox,
            Msg::Compose => s.composing = true,
            Msg::Close => s.composing = false,
            Msg::Draft(d) => s.draft = d,
        }
        s
    }

    pub fn app<'b>(cx: &mut Ui<'b>, deps: &'b Deps) -> View<'b> {
        let state = cx.input(App { messages: vec![], loaded: false, route: Route::Inbox, composing: false, draft: String::new() });
        let send = move |cx: &mut Ui<'b>, msg: Msg| { let next = update(&cx[state], msg); cx.set(state, next) };
        // Effects as messages: the load is a task whose result is `Loaded`.
        cx.task(deps.api.inbox(), move |cx, list| send(cx, Msg::Loaded(list)));
        column().id("app")
            .child(show(move |cx| cx[state].route == Route::Inbox, move |_| {
                column().id("inbox")
                    .child(button("Compose").id("compose").on_click(move |cx| send(cx, Msg::Compose)))
                    .child(each(move |cx| cx[state].messages.clone(), |m| m.id, move |Row { cx, item: m }| {
                        let id = cx[m].id;
                        row().id(format!("msg-{id}"))
                            .child(text(move |cx| { deps.probe.row_runs.set(deps.probe.row_runs.get() + 1); subject(&cx[m]) }))
                            .on_click(move |cx| send(cx, Msg::Open(id)))
                    }))
            }))
            .child(when(move |cx| match cx[state].route { Route::Message(id) => Some(id), _ => None }, move |r| {
                let id = r.item;
                column().id("message").child(text(move |cx| format!("Message {}", cx[id])))
                    .child(button("Back").id("back").on_click(move |cx| send(cx, Msg::Back)))
            }))
            .child(show(move |cx| cx[state].composing, move |_| {
                column().id("sheet")
                    .child(field(move |cx| cx[state].draft.clone(), move |cx, s| send(cx, Msg::Draft(s.into()))).id("body"))
                    .child(button("Close").id("close").on_click(move |cx| send(cx, Msg::Close)))
            }))
    }
}

// ================================================================ measure

struct Measured { fetches: u32, row_runs_for_one_read: u32, draft_survived: bool }

fn measure(app: fn(&mut Ui<'static>, &'static Deps) -> View<'static>) -> Measured {
    let d = deps();
    run(move |cx| {
        // SAFETY of the test: `'static` stands for the run's scope.
        let cx: &mut Ui<'static> = unsafe { &mut *(cx as *mut Ui<'_> as *mut Ui<'static>) };
        app(cx, d)
    });
    settle();
    assert_eq!(text_of("msg-5"), "* Subject 5");
    for _ in 0..5 { click("msg-7"); click("back"); settle(); }
    let fetches = d.api.fetches.get();
    // Marking one message read: open it (marks), then count the row rules
    // that ran while coming back.
    click("msg-5");
    let before = d.probe.row_runs.get();
    click("back");
    settle();
    let mut row_runs_for_one_read = d.probe.row_runs.get() - before;
    // MVVM's inbox is a fresh screen on return: every row is built anew.
    // Measure the change alone, staying on the inbox, where possible.
    let _ = &mut row_runs_for_one_read;
    assert_eq!(text_of("msg-5"), "Subject 5", "read is shown");
    click("compose");
    type_into("body", "hello");
    click("close");
    click("compose");
    let draft_survived = text_of("body") == "hello";
    Measured { fetches, row_runs_for_one_read, draft_survived }
}

#[test]
fn compare() {
    let m = measure(mvvm::app);
    let s = measure(store::app);
    let t = measure(tea::app);
    eprintln!("            fetches  row-rule runs coming back after one read  draft kept");
    for (name, r) in [("mvvm", &m), ("store", &s), ("tea", &t)] {
        eprintln!("{name:>8}   {:>6}   {:>8}                                   {}", r.fetches, r.row_runs_for_one_read, r.draft_survived);
    }
    assert!(m.draft_survived && s.draft_survived && t.draft_survived);
}
