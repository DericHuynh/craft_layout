//! A cell, a derived cell, an effect, GPUI-style styling and `show`.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.
use craft_ui::rx::button;
use craft_ui::prelude::*;
use craft_ui::theme::colors;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Value,
    Inc,
    Dec,
}

impl Names<kind::Id> for Ids {}

fn counter<'b>(cx: &mut Ui<'b>, initial: i32) -> View<'b> {
    let count = cx.input(initial);
    let doubled = cx.derive(move |cx| cx[count] * 2);
    // Solid 2.0 effects: compute tracks, apply runs after the transaction.
    let previous = cx.alloc(core::cell::Cell::new(None::<i32>));
    cx.effect(move |cx| cx[count], move |_, now| println!("count {:?} -> {now}", previous.replace(Some(now))));

    let step = move |name: &str, id: Ids, delta: i32| {
        button()
            .id(id)
            .size_9()
            .flex_row()
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(colors().secondary)
            .hover(|s| s.bg(colors().secondary_hover))
            .active(|s| s.bg(colors().secondary_active))
            .child(label(craft_ui::rx::Text::data(name)))
            .on_click(move |cx| cx[count] += delta)
    };

    column()
        .w(px(320.))
        .gap_4()
        .p_6()
        .rounded_xl()
        .border_1()
        .border_color(colors().border)
        .bg(colors().background)
        .shadow_md()
        .child(label(craft_ui::rx::Text::fixed("Counter")).text_lg().font_semibold())
        .child(
            row().items_center()
                .gap_3()
                .child(step("-", Ids::Dec, -1))
                .child(text(move |cx| cx[count].to_string()).id(Ids::Value).w(px(48.)).text_2xl().font_bold().text_center())
                .child(step("+", Ids::Inc, 1)),
        )
        .child(text(move |cx| format!("doubled: {}", cx[doubled])).text_color(colors().muted_foreground))
        .child(show(
            move |cx| cx[count] >= 3,
            |_| column().w_fit().px_2().py_0p5().rounded_full().bg(colors().success).text_color(colors().success_foreground).text_xs().child(craft_ui::rx::Text::fixed("High score!")).into(),
        ))
        .child(show(move |cx| cx[count] < 3, |_| label(craft_ui::rx::Text::fixed("Click + three times")).text_xs().text_color(colors().muted_foreground).into()))
        .into()
}

fn main() {
    let mut app = Harness::rx(400.0, 280.0, |cx| column().p_8().child(counter(cx, 0)).into());
    app.save_svg("target/frames/counter-0.svg");
    app.click(Ids::Inc).click(Ids::Inc).click(Ids::Inc);
    app.hover(Ids::Dec);
    app.save_svg("target/frames/counter-3.svg");
    println!("value = {}", app.text(Ids::Value));
}
