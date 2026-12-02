//! An admin console: a navigation stack, a reusable stateful widget in
//! list rows, services behind traits (faked in tests), state shared across
//! screens, and a refresh button that calls a ViewModel's async method.

use mvvm_sim::*;
use craft_reactive::{Derived, Input};
use std::cell::RefCell;

type In<'b, T> = &'b Input<'static, T>;

// ---------------------------------------------------------------- Model

#[derive(Clone, PartialEq, Debug)]
pub struct User { pub id: u64, pub name: String, pub role: String }

/// The users service, behind a trait so tests can fake it.
pub trait Users {
    fn list(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<User>> + '_>>;
    fn rename(&self, id: u64, name: String) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + '_>>;
}

pub struct FakeUsers { pub users: RefCell<Vec<User>>, pub fetches: RefCell<u32> }
impl Users for FakeUsers {
    fn list(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<User>> + '_>> {
        Box::pin(async move { *self.fetches.borrow_mut() += 1; self.users.borrow().clone() })
    }
    fn rename(&self, id: u64, name: String) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + '_>> {
        Box::pin(async move {
            if name.trim().is_empty() { return Err("empty name".into()) }
            for u in self.users.borrow_mut().iter_mut() { if u.id == id { u.name = name.clone() } }
            Ok(())
        })
    }
}

pub struct Deps<'d> { pub users: &'d dyn Users }

// ------------------------------------------------- a reusable widget

/// An inline editor: shows a value, edits a local draft on demand. Its
/// state is its own (its scope's); the owner gets the result by callback.
pub fn inline_editor<'b>(cx: &mut Ui<'b>, id: String, value: impl Fn(&Ctx) -> String + 'b, on_commit: &'b dyn Fn(&mut Ctx, String)) -> View<'b> {
    let editing = cx.input(false);
    let draft = cx.input(String::new());
    let value = cx.alloc(value);
    row().id(id.clone())
        .child(show(move |cx| !cx[editing], move |_| text(move |cx| value(cx))))
        .child(show(move |cx| cx[editing], move |_| field(move |cx| cx[draft].clone(), move |cx, s| cx[draft] = s.into()).id(format!("{id}-field"))))
        .child(el("button").id(format!("{}-edit", "e")).on_click(move |cx| {
            if cx[editing] { let d = cx[draft].clone(); on_commit(cx, d); cx[editing] = false }
            else { cx[draft] = value(cx); cx[editing] = true }
        }))
}

// ------------------------------------------------------ ViewModels

pub struct UsersVm<'b> {
    pub users: In<'b, Vec<User>>,
    pub error: In<'b, Option<String>>,
    pub deps: &'b Deps<'b>,
    this: craft_reactive::Scope<'b>,
}

impl<'b> UsersVm<'b> {
    pub fn new(cx: &mut Ui<'b>, deps: &'b Deps<'b>) -> &'b Self {
        let (users, error) = (cx.input(Vec::<User>::new()), cx.input(None));
        let this = cx.this();
        let vm = cx.alloc(UsersVm { users, error, deps, this });
        vm.refresh_in(cx);
        vm
    }
    fn refresh_in(&'b self, cx: &mut Ui<'b>) {
        cx.task(self.deps.users.list(), move |cx, list| cx[self.users] = list);
    }
    /// From a handler: re-enters the screen's scope, so the fetch stops
    /// if the screen closes.
    pub fn refresh(&'b self, cx: &mut Ctx) { enter(cx, self.this, |s| self.refresh_in(s)); }
    pub fn name(&self, cx: &Ctx, id: u64) -> String { cx[self.users].iter().find(|u| u.id == id).map(|u| u.name.clone()).unwrap_or_default() }
    /// Optimistic rename, rolled back on failure.
    pub fn rename(&'b self, cx: &mut Ctx, id: u64, name: String) {
        let old = self.name(cx, id);
        if let Some(u) = cx[self.users].iter_mut().find(|u| u.id == id) { u.name = name.clone() }
        enter(cx, self.this, |s| s.task(self.deps.users.rename(id, name), move |cx, res: Result<(), String>| if let Err(e) = res {
            if let Some(u) = cx[self.users].iter_mut().find(|u| u.id == id) { u.name = old }
            cx[self.error] = Some(e);
        }));
    }
}

// ------------------------------------------------------- Coordinator

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen { Users, User(u64), Audit }

pub struct Nav<'b> {
    pub stack: In<'b, Vec<Screen>>,
    /// Shared across screens: the user picked in the list stays picked.
    pub selected: In<'b, Option<u64>>,
    pub deps: &'b Deps<'b>,
}

impl<'b> Nav<'b> {
    pub fn push(&self, cx: &mut Ctx, s: Screen) { cx[self.stack].push(s) }
    pub fn pop(&self, cx: &mut Ctx) { if cx[self.stack].len() > 1 { cx[self.stack].pop(); } }
    pub fn top(&self, cx: &Ctx) -> Screen { *cx[self.stack].last().unwrap() }
}

pub fn app<'b>(cx: &mut Ui<'b>, deps: &'b Deps<'b>) {
    let (stack, selected) = (cx.input(vec![Screen::Users]), cx.input(None));
    let nav = cx.alloc(Nav { stack, selected, deps });
    // Each stack entry is a screen with its own scope, kept while it is on
    // the stack (a pushed screen keeps the one below alive, as a nav stack
    // should). Keyed by depth.
    cx.add(column().id("app").child(each(move |cx| (0..cx[nav.stack].len() as u64).collect(), move |cx, depth| {
        // ESCAPE HATCH: the row gets its key, not its item; it reads the
        // screen at its depth once, untracked, and is rebuilt only when its
        // depth goes away (a replaced top keeps its old screen).
        let screen = cx.cx()[nav.stack][depth as usize];
        let shown = move |cx: &Ctx| cx[nav.stack].len() as u64 == depth + 1;
        match screen {
            Screen::Users => { let vm = UsersVm::new(cx, nav.deps); users_screen(cx, nav, vm, shown) }
            Screen::User(id) => column().id(format!("user-{id}")).child(show(shown, move |_| label("detail")))
                .child(el("button").id("pop").on_click(move |cx| nav.pop(cx))),
            Screen::Audit => column().id("audit"),
        }
    })));
}

fn users_screen<'b>(cx: &mut Ui<'b>, nav: &'b Nav<'b>, vm: &'b UsersVm<'b>, shown: impl Fn(&Ctx) -> bool + 'b) -> View<'b> {
    let shown = cx.alloc(shown);
    let commit: &'b dyn Fn(&mut Ctx, String) = cx.alloc(move |cx: &mut Ctx, name: String| if let Some(id) = cx[nav.selected] { vm.rename(cx, id, name) });
    column().id("users")
        .child(el("button").id("refresh").on_click(move |cx| vm.refresh(cx)))
        .child(show(move |cx| shown(cx), move |_| label("(top)")))
        .child(each(move |cx| cx[vm.users].iter().map(|u| u.id).collect(), move |cx, id| {
            // A stateful widget per row, with its own scope.
            let ed = inline_editor(cx, format!("name-{id}"), move |cx| vm.name(cx, id), commit);
            row().id(format!("row-{id}"))
                .child(ed)
                .child(el("button").id(format!("open-{id}")).on_click(move |cx| { cx[nav.selected] = Some(id); nav.push(cx, Screen::User(id)) }))
        }))
}

// ------------------------------------------------------------- tests

fn fake() -> &'static FakeUsers {
    Box::leak(Box::new(FakeUsers { users: RefCell::new(vec![
        User { id: 1, name: "Ada".into(), role: "admin".into() },
        User { id: 2, name: "Grace".into(), role: "dev".into() },
    ]), fetches: RefCell::new(0) }))
}

#[test]
fn stack_rows_widgets_and_refresh() {
    let f = fake();
    let deps: &'static Deps<'static> = Box::leak(Box::new(Deps { users: f }));
    run(move |cx| app(cx, deps));
    settle();
    assert_eq!(text_of("users"), "(top) Ada Grace");
    // Push a detail screen: the list stays mounted under it.
    click("open-2");
    assert!(exists("user-2") && exists("users"));
    assert_eq!(text_of("users"), "Ada Grace", "the list is no longer on top");
    click("pop");
    assert!(!exists("user-2"));
    // Refresh from a handler.
    click("refresh");
    settle();
    assert_eq!(*f.fetches.borrow(), 2);
}
