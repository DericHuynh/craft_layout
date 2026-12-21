//! Run with `cargo run --example model_bindings`.
use craft_ui::{
    prelude::*,
    rx::components::{Button, Checkbox, TextInput},
};

#[derive(Model, Default)]
struct Search {
    query: String,
    case_sensitive: bool,
}

#[derive(Model, Default)]
struct Workspace {
    #[model]
    search: Search,
    user_edits: usize,
}

#[name(Id)]
enum Ids {
    Query,
    Case,
    Summary,
    Reset,
}

fn search_form<'b>(state: &'b ModelHandle<'b, Workspace>) -> Element<'b> {
    column()
        .child(
            TextInput::new(state.search.query)
                .id(Ids::Query)
                .label(Text::untranslated("Search"))
                .on_change(move |cx, _| cx[state.user_edits] += 1),
        )
        .child(
            Checkbox::new(state.search.case_sensitive)
                .id(Ids::Case)
                .label(Text::untranslated("Match case")),
        )
        .child(
            Button::new(Text::untranslated("Clear"))
                .id(Ids::Reset)
                .on_click(move |cx| cx[state.search] = Search::default()),
        )
        .child(
            text(move |cx| {
                Text::data(format!(
                    "{} / {} / {}",
                    cx[state.search.query], cx[state.search.case_sensitive], cx[state.user_edits]
                ))
            })
            .id(Ids::Summary),
        )
}

fn main() {
    let mut app = Harness::rx(360., 320., |cx| {
        let state = cx.model_ref(Workspace::default());
        search_form(state).into()
    });
    app.click(Ids::Query).type_text("a").click(Ids::Case);
    assert_eq!(app.text(Ids::Summary), "a / true / 1");
    app.click(Ids::Reset);
    assert_eq!(app.text(Ids::Summary), " / false / 1");
}
