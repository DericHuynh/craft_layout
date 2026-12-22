//! State written from where it is natural to write it: a handler kept in a
//! `let` and shared, and a control in a table's cell.
#![deny(dead_code, deprecated)]
use craft_ui::{prelude::*, rx::components::*};

#[messages]
enum Msg { #[text("Add")] Add, #[text("More")] More, #[text("Rows")] Rows, #[text("{0}")] Count(u32) }

mod other { pub struct Ctx(pub u32); }

#[view]
fn counter(cx: &mut Ui) {
    let count = cx.input(1u32);
    let doubled = move |cx: &Ctx| cx[count] * 2;
    let add = move |cx: &mut Ui| cx[count] += 1;
    // A closure with a type of its own, and a `Ctx` that is not Craft's, are
    // left as they are.
    let any: fn(&mut Ui) = |_: &mut Ui| {};
    let theirs = |ctx: &other::Ctx| ctx.0;
    assert_eq!(theirs(&other::Ctx(1)), 1);
    // `Ui<'_>` still means any scope.
    let nothing = |_: &mut Ui<'_>| {};
    column()
        .child(Button::new(Msg::Add).on_press(add))
        .child(Button::new(Msg::More).on_press(move |cx| { nothing(cx); any(cx); add(cx); add(cx); }))
        .child(text(move |cx| Msg::Count(doubled(cx))))
}

#[ui_test]
fn a_handler_in_a_let_is_shared_by_two_buttons(app: &mut TestApp) {
    app.mount(counter);
    app.button(Msg::Add).click();
    app.button(Msg::More).click();
    app.expect_message(Msg::Count(8));
}

#[view]
fn rows(cx: &mut Ui) {
    let rows = cx.keyed::<u32, &str>();
    cx.insert(rows, 3, "Ana");
    cx.insert(rows, 4, "Ben");
    let removed = cx.input(0u32);
    column()
        .child(text(move |cx| Msg::Count(cx[removed])))
        .child(Table::new(rows).label(Msg::Rows)
            .column(|c| c.text(Msg::Rows, |_, name| Text::data(*name)))
            .column(move |c| c.cell(Msg::Add, move |TableCell { entry, .. }| {
                let id = *entry.key();
                Button::new(Text::data(id.to_string())).on_press(move |cx| {
                    cx[removed] += id;
                    cx.remove(rows, &id);
                }).into()
            })))
}

#[ui_test]
fn a_button_in_a_cell_writes_the_page(app: &mut TestApp) {
    app.mount(rows);
    app.button("4").click();
    app.expect_message(Msg::Count(4));
    app.button("3").click();
    app.expect_message(Msg::Count(7));
}

#[derive(Model, Clone, PartialEq, Default)]
struct Draft { name: String }

/// Used on the live model alone, on a plain value alone, and both: none is
/// dead code, which this file denies.
#[computed]
impl Draft {
    fn live(&self) -> bool { self.name.is_empty() }
    fn plain(&self) -> usize { self.name.len() }
    #[deprecated(note = "use plain")]
    #[allow(dead_code)]
    fn old(&self) -> usize { self.name.len() }
    fn either(&self) -> bool { !self.live() }
}

#[ui_test]
fn a_computed_method_used_either_way_is_used(app: &mut TestApp) {
    app.mount(|cx| {
        let draft = cx.model(Draft::default());
        text(move |cx| Msg::Count(u32::from(draft.either()(cx)))).into()
    });
    app.expect_message(Msg::Count(0));
    assert_eq!(Draft { name: "Ana".into() }.plain(), 3);
}
