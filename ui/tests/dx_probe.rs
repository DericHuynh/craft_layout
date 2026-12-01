//! A small app written the way the API reads, as a check that it composes:
//! props by reference, a store, a context borrowed from an ancestor, async
//! data, and boundaries.

use craft_ui::components::*;
use craft_ui::prelude::*;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Draft,
    Add,
    T(u32),
}

impl craft_ui::name::IdKey for Ids {}


#[derive(Clone, PartialEq, Debug)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

struct Api {
    base: String,
}

/// A row: its item as a read-only signal, a callback borrowed from the
/// list. Nothing is cloned.
fn todo_row<'a>(todo: &'a ReadSignal<Todo>, toggle: &'a dyn Fn(u32)) -> View<'a> {
    let id = todo.with_untracked(|todo| todo.id);
    row().items_center()
        .gap_2()
        .child(button().id(Ids::T(id)).on_click(move |_| toggle(id)).child(text(move || if todo.with(|todo| todo.done) { "[x]" } else { "[ ]" })))
        .child(text(move || todo.with(|todo| todo.title.clone())))
        .into_view()
}

fn app<'a>(cx: Cx<'a>) -> View<'a> {
    let todos = cx.store(vec![Todo { id: 1, title: "a".into(), done: false }]);
    let draft = cx.signal(String::new());
    let api: &Api = cx.expect_context();
    let count = cx.async_memo(move || async move {
        sleep(10.0).await;
        api.base.len() as u32
    });
    let toggle: &dyn Fn(u32) = cx.alloc(move |id| {
        todos.update(move |todos| {
            if let Some(todo) = todos.iter_mut().find(|todo| todo.id == id) {
                todo.done = !todo.done;
            }
        })
    });
    column()
        .child(TextInput::new(draft).id(Ids::Draft).placeholder("New todo"))
        .child(
            button()
                .id(Ids::Add)
                .on_click(move |_| {
                    let title = draft.get();
                    todos.update(move |todos| {
                        let id = todos.len() as u32 + 1;
                        todos.push(Todo { id, title, done: false })
                    });
                    draft.set(String::new());
                })
                .child("Add"),
        )
        .child(for_each(move || todos.get(), |todo| todo.id, move |_, todo, _| todo_row(todo, toggle)))
        .child(loading(move |_| text(move || format!("server {}", count.get())).into_view()).fallback(|_| text("...").into_view()))
        .child(errored(|_| text(|| throw::<String>("boom")).into_view()).fallback(|_, error, _reset| text(format!("error: {error}")).into_view()))
        .into_view()
}

#[test]
fn the_app_composes() {
    let mut h = Harness::new(400.0, 300.0, |cx| {
        cx.provide(Api { base: "https://x".into() });
        app(cx)
    });
    h.click(Ids::Draft);
    h.type_text("b");
    h.click(Ids::Add);
    h.click(Ids::T(1));
    h.advance(20.0);
    assert!(h.exists("b"), "the new todo shows");
    assert!(h.exists("[x]"), "the first todo toggled");
    assert!(h.exists("server 9"), "the async value landed");
    assert!(h.exists("error: boom"), "the boundary caught the failure");
    assert_eq!(h.text(Ids::Draft), "New todo", "the draft was cleared: the placeholder shows");
}
