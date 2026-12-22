//! A handler kept in a `let` whose context names no scope.
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

fn counter<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let count = cx.input(0u32);
    let add = move |cx: &mut Ui| cx[count] += 1;
    column().child(Button::new(Text::data("a")).on_press(add)).child(Button::new(Text::data("b")).on_press(add)).into()
}

fn main() { let _ = Harness::rx(300.0, 200.0, counter); }
