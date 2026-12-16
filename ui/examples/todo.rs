//! A todo list: a cell of items, a keyed list whose rows keep their
//! elements as items change, counts derived from the items, a field that
//! adds on Enter, and filters. `main` drives it as a user would and checks
//! what it shows.
use craft_ui::a11y::Role;
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, ButtonGroup, Checkbox, TextInput};
use craft_ui::theme::colors;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Draft, Add, Count, Clear, Filters, Delete(u32) }
impl Names<kind::Id> for Ids {}

#[derive(Clone, Debug, PartialEq)]
struct Todo { id: u32, title: String, done: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter { All, Open, Done }

impl Filter {
    fn keeps(self, todo: &Todo) -> bool {
        match self { Filter::All => true, Filter::Open => !todo.done, Filter::Done => todo.done }
    }
}

fn todos<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let items = cx.input(Vec::<Todo>::new());
    let draft = cx.input(String::new());
    let filter = cx.input(Filter::All);
    let shown = cx.derive(move |cx| cx[items].iter().filter(|t| cx[filter].keeps(t)).cloned().collect::<Vec<_>>());
    let open = cx.derive(move |cx| cx[items].iter().filter(|t| !t.done).count());
    // The Add button and Enter in the field do the same.
    let add = move |cx: &mut Ctx<'b>| {
        let title = cx[draft].trim().to_string();
        if title.is_empty() { return; }
        let id = cx[items].iter().map(|t| t.id).max().unwrap_or(0) + 1;
        cx[items].push(Todo { id, title, done: false });
        cx[draft] = String::new();
    };
    let filters = [(Filter::All, "All"), (Filter::Open, "Open"), (Filter::Done, "Done")].into_iter()
        .fold(ButtonGroup::new().id(Ids::Filters).outline().selected(filter), |group, (f, name)| group.option(f, Button::new(Text::untranslated(name))));
    let list = for_each(move |cx| cx[shown].clone()).key(|t: &Todo| t.id).row(move |row| {
        let (id, todo, title) = (row.cx[row.item].id, row.item, row.cx[row.item].title.clone());
        // A row edits its item in the list by id.
        let done = Binding::split(move |cx| cx[todo].done, move |cx, on| if let Some(t) = cx[items].iter_mut().find(|t| t.id == id) { t.done = on });
        row_of(done, title, Button::new(Text::untranslated("Delete")).id(Ids::Delete(id)).ghost().on_click(move |cx| cx[items].retain(|t| t.id != id)))
    });
    column().w(px(420.)).gap_3().p_6().rounded_xl().border_1().border_color(Sides::ALL, colors().border)
        .child(label(Text::untranslated("Todos")).text_lg().font_semibold())
        .child(row().gap_2().on(KeyDown, move |cx, e| if e.is(Key::Enter) { add(cx) })
            .child(div().flex_1().child(TextInput::new(draft).id(Ids::Draft).label(Text::untranslated("New todo")).placeholder(Text::untranslated("What needs doing?"))))
            .child(Button::new(Text::untranslated("Add")).id(Ids::Add).primary().on_click(move |cx| add(cx))))
        .child(filters)
        .child(column().gap_1().child(list))
        .child(row().items_center().justify_between()
            .child(text(move |cx| Text::data(format!("{} left", cx[open]))).id(Ids::Count).text_sm().text_color(colors().muted_foreground))
            .child(Button::new(Text::untranslated("Clear done")).id(Ids::Clear).ghost()
                .disabled(move |cx| cx[open] == cx[items].len())
                .on_click(move |cx| cx[items].retain(|t| !t.done))))
        .into()
}

/// One item: its box (named by its title) and its delete button.
fn row_of<'c>(done: Binding<'c, bool>, title: String, delete: Button<'c>) -> View<'c> {
    row().items_center().gap_2()
        .child(div().flex_1().child(Checkbox::new(done).label(Text::data(title))))
        .child(delete)
        .into()
}

pub fn main() {
    let mut app = Harness::rx(480.0, 480.0, |cx| column().p_6().child(todos(cx)).into());
    for title in ["Buy milk", "Write the report", "Call Ada"] {
        app.click(Ids::Draft).type_text(title).press(Key::Enter);
    }
    assert_eq!(app.text(Ids::Count), "3 left");
    assert_eq!(app.text(Ids::Draft), "What needs doing?", "the field empties after adding: its placeholder shows");
    app.click(Role::Checkbox.labeled("Write the report"));
    assert_eq!(app.text(Ids::Count), "2 left");
    app.click("Done");
    assert!(app.exists("Write the report") && !app.exists("Buy milk"), "Done shows the done item alone");
    app.click("All").click(Ids::Clear);
    assert!(!app.exists("Write the report"), "Clear done removes it");
    app.click(Ids::Delete(1));
    assert!(!app.exists("Buy milk") && app.exists("Call Ada"));
    assert_eq!(app.text(Ids::Count), "1 left");
    app.save_svg("target/frames/todo.svg");
    println!("todo: ok");
}
