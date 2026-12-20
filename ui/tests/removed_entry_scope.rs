//! A row showing an entry's fields, keyed by a selection: removing the
//! entry and clearing the selection in one handler takes the row away
//! before anything in it reads the entry again, even with a rule made
//! before the row (a responsive shell) reading the layout: the layout's
//! rule reads no cell of the row (a text field's caret places are the
//! field's own rule).

use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, TextInput};
use craft_ui::rx::Model;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Delete, Name, Pick }
impl Names<kind::Id> for Ids {}

#[derive(Model, Clone, PartialEq, Debug)]
struct Shape { name: String, x: f32 }

#[test]
fn a_removed_entrys_row_goes_before_its_fields_read_it() {
    let mut app = Harness::rx(400.0, 300.0, move |cx| {
        let shapes = cx.keyed::<u32, Shape>();
        cx.insert(shapes, 1, Shape { name: "frame".into(), x: 0.0 });
        cx.insert(shapes, 2, Shape { name: "avatar".into(), x: 0.0 });
        let selected = cx.input(2u32);
        // Made first, so delivered first: it reads the layout.
        let size = cx.bounds_cell();
        let narrow = cx.derive(move |cx| { let w = cx[size].width; w > 0.0 && w < 100.0 });
        cx.effect(move |cx| cx[narrow], |_, _| {});
        let panel = for_each(move |cx| { let id = cx[selected]; (id != 0).then_some((id, id)) }).pairs().row(move |row| {
            let id = row.cx[row.item];
            let s = row.cx.cells_of(shapes, &id);
            column().child(TextInput::new(s.name).id(Ids::Name)).child(text(move |cx| Text::data(format!("{}", cx[s.x])))).into()
        });
        column().bounds(size)
            .child(panel)
            .child(Button::new(Text::data(String::from("pick"))).id(Ids::Pick).on_click(move |cx| cx[selected] = 1))
            .child(Button::new(Text::data(String::from("delete"))).id(Ids::Delete).on_click(move |cx| { cx.remove(shapes, &1); cx[selected] = 0; }))
            .into()
    });
    app.advance(16.0);
    assert!(app.exists(Ids::Name));
    app.click(Ids::Pick);
    app.advance(16.0);
    app.click(Ids::Delete);
    app.advance(16.0);
    assert!(!app.exists(Ids::Name), "the row is gone");
}
