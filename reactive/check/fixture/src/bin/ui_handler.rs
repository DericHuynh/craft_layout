use craft_ui::prelude::*;
use craft_ui::rx::button;

fn counter<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let a = cx.input(1i32);
    let b = cx.input(2i32);
    let first = &mut cx[a];
    let second = &mut cx[b];
    *first += *second;
    button()
        .on(Click, move |cx, _| { let x = &mut cx[a]; let y = &mut cx[b]; *x += *y; })
        .style_with(move |cx, s| { cx[a] += 1; s })
        .into()
}

fn main() { let _ = counter; }
