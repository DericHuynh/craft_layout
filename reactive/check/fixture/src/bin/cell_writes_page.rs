//! A table cell that writes a cell of the page, built with `view`.
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Table};

fn rows<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let rows = cx.keyed::<u32, u32>();
    let count = cx.input(0u32);
    Table::new(rows).column(move |c| c.view(Text::data("n"), move |_, _| {
        Button::new(Text::data("add")).on_press(move |cx| cx[count] += 1).into()
    })).into()
}

fn main() { let _ = Harness::rx(300.0, 200.0, rows); }
