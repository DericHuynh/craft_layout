//! The same in a closure given to the free function `view`, whose scope has
//! no name, and which is no table cell.
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

fn page<'b>(_: &mut Ui<'b>) -> View<'b> {
    view(|cx| {
        let count = cx.input(0u32);
        let add = move |cx: &mut Ui| cx[count] += 1;
        Button::new(Text::data("a")).on_press(add)
    })
}

fn main() { let _ = Harness::rx(300.0, 200.0, page); }
