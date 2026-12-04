//! A small app written the way the new API reads (`craft_ui::rx`), as a
//! check that it composes: a list of cells edited in place, rows that get
//! their item as a cell, a service from context, async data, and a failure
//! shown as a value.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::rx::{self, Input};

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Draft,
    Add,
    T(u32),
}

impl Names<kind::Id> for Ids {}

#[derive(Clone, PartialEq, Debug)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

struct Api {
    base: String,
}

/// Where the app finds its API client: provided at the top.
struct ApiKey;
impl env::EnvKey for ApiKey { type Value = Option<std::rc::Rc<Api>>; fn default() -> Self::Value { None } }

/// A row: its item as a cell that follows it, the list to toggle it in.
/// Nothing is cloned.
fn todo_row<'c, 'b: 'c>(todo: &'c Input<'static, Todo>, todos: &'b Input<'static, Vec<Todo>>, id: u32) -> View<'c> {
    row().items_center()
        .gap_2()
        .child(rx::button().id(Ids::T(id)).on(Click, move |cx, _| {
            if let Some(todo) = cx[todos].iter_mut().find(|todo| todo.id == id) { todo.done = !todo.done; }
        }).child(text(move |cx| Text::data(String::from(if cx[todo].done { "[x]" } else { "[ ]" })))))
        .child(text(move |cx| Text::data(cx[todo].title.clone())))
        .into()
}

fn app<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let todos = cx.input(vec![Todo { id: 1, title: "a".into(), done: false }]);
    let draft = cx.input(String::new());
    let api = env::get(cx.ctx(), ApiKey).expect("an Api provided");
    let count = cx.resource(|_| (), move |()| {
        let api = api.clone();
        async move {
            craft_ui::tasks::sleep(10.0).await;
            api.base.len() as u32
        }
    });
    let failed = cx.derive(|_| Err::<String, String>(String::from("boom")));
    let value = count.value;
    column()
        .child(rx::components::TextInput::new(draft).id(Ids::Draft).placeholder(Text::fixed("New todo")))
        .child(rx::button().id(Ids::Add).on(Click, move |cx, _| {
            let title = core::mem::take(&mut cx[draft]);
            let id = cx[todos].len() as u32 + 1;
            cx[todos].push(Todo { id, title, done: false });
        }).child(Text::fixed("Add")))
        .child(for_each(move |cx| cx[todos].clone()).key(|todo: &Todo| todo.id).row(move |row| {
            let id = row.cx.ctx()[row.item].id;
            todo_row(row.item, todos, id)
        }))
        .child(text(move |cx| Text::data(cx[value].map_or_else(|| String::from("..."), |n| format!("server {n}")))))
        .child(text(move |cx| Text::data(match &cx[failed] { Ok(v) => v.clone(), Err(error) => format!("error: {error}") })))
        .into()
}

#[test]
fn the_app_composes() {
    let mut h = Harness::rx(400.0, 300.0, |_| env::provide(ApiKey, Some(std::rc::Rc::new(Api { base: "https://x".into() })), app));
    h.click(Ids::Draft);
    h.type_text("b");
    h.click(Ids::Add);
    h.click(Ids::T(1));
    h.advance(20.0);
    assert!(h.exists("b"), "the new todo shows");
    assert!(h.exists("[x]"), "the first todo toggled");
    assert!(h.exists("server 9"), "the async value landed");
    assert!(h.exists("error: boom"), "the failure shows as a value");
    assert_eq!(h.text(Ids::Draft), "New todo", "the draft was cleared: the placeholder shows");
}
