//! A cell, a derived cell, an effect, GPUI-style styling and `show`.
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

#[messages]
enum Msg {
    #[text("Counter")] Counter,
    #[text("-")] Decrease,
    #[text("+")] Increase,
    #[text("doubled: {0}")] Doubled(i32),
    #[text("High score!")] HighScore,
    #[text("Click + three times")] Hint,
}

#[view]
fn counter(cx: &mut Ui, initial: i32) {
    let count = cx.input(initial);
    let doubled = cx.derive(move |cx| cx[count] * 2);
    // Solid 2.0 effects: compute tracks, apply runs after the transaction.
    let previous = cx.alloc(core::cell::Cell::new(None::<i32>));
    cx.effect(move |cx| cx[count], move |_, now| println!("count {:?} -> {now}", previous.replace(Some(now))));

    let step = move |name: Msg, id: Ids, delta: i32| {
        button()
            .id(id)
            .size_9()
            .flex_row()
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(colors().secondary)
            .when(State::Hover, |s| s.bg(colors().secondary_hover))
            .when(State::Pressed, |s| s.bg(colors().secondary_active))
            .child(label(name))
            .on(Click, move |cx, _| cx[count] += delta)
    };

    column()
        .w(px(320.))
        .gap_4()
        .p_6()
        .rounded_xl()
        .border_1()
        .border_color(Sides::ALL, colors().border)
        .bg(colors().background)
        .shadow_md()
        .child(label(Msg::Counter).text_lg().font_semibold())
        .child(
            row().items_center()
                .gap_3()
                .child(step(Msg::Decrease, Ids::Dec, -1))
                .child(text(move |cx| Text::data(cx[count].to_string())).id(Ids::Value).w(px(48.)).text_2xl().font_bold().text_center())
                .child(step(Msg::Increase, Ids::Inc, 1)),
        )
        .child(text(move |cx| Msg::Doubled(cx[doubled])).text_color(colors().muted_foreground))
        .child(show(move |cx| cx[count] >= 3).then_element(|_| column().w_fit().px_2().py_0p5().rounded_full().bg(colors().success).text_color(colors().success_foreground).text_xs().child(Msg::HighScore)))
        .child(show(move |cx| cx[count] < 3).then_element(|_| label(Msg::Hint).text_xs().text_color(colors().muted_foreground)))
}

pub fn main() {
    let mut app = Harness::rx(400.0, 280.0, |cx| column().p_8().child(counter(cx, 0)).into());
    app.save_svg("target/frames/counter-0.svg");
    app.click(Ids::Inc).click(Ids::Inc).click(Ids::Inc);
    app.hover(Ids::Dec);
    app.save_svg("target/frames/counter-3.svg");
    println!("value = {}", app.text(Ids::Value));
}
