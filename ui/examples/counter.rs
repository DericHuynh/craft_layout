//! A signal, a memo, a split effect, GPUI-style styling and `show`.
use craft_ui::prelude::*;

fn counter<'a>(cx: Cx<'a>, initial: i32) -> View<'a> {
    let count = cx.signal(initial);
    let doubled = cx.memo(move || count.get() * 2);
    // Solid 2.0 effects: compute tracks, apply runs after the flush.
    cx.effect(move || count.get(), |count, previous| println!("count {previous:?} -> {count}"));

    let step = move |label: &'a str, id: &'a str, delta: i32| {
        button()
            .id(id)
            .size_9()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(colors().secondary)
            .hover(|s| s.bg(colors().secondary_hover))
            .active(|s| s.bg(colors().secondary_active))
            .child(label)
            .on_click(move |_| count.set_with(|count| count + delta))
    };

    v_flex()
        .w(px(320.))
        .gap_4()
        .p_6()
        .rounded_xl()
        .border_1()
        .border_color(colors().border)
        .bg(colors().background)
        .shadow_md()
        .child(text("Counter").text_lg().font_semibold())
        .child(
            h_flex()
                .gap_3()
                .child(step("-", "dec", -1))
                .child(text(move || count.get().to_string()).id("value").w(px(48.)).text_2xl().font_bold().text_center())
                .child(step("+", "inc", 1)),
        )
        .child(text(move || format!("doubled: {}", doubled.get())).text_color(colors().muted_foreground))
        .child(
            show(
                move || count.get() >= 3,
                |_| div().self_start().px_2().py_0p5().rounded_full().bg(colors().success).text_color(colors().success_foreground).text_xs().child("High score!").into_view(),
            )
            .fallback(|_| text("Click + three times").text_xs().text_color(colors().muted_foreground).into_view()),
        )
        .into_view()
}

fn main() {
    let mut app = Harness::new(400.0, 280.0, |cx| div().p_8().child(counter(cx, 0)).into_view());
    app.save_svg("target/frames/counter-0.svg");
    app.click("#inc").click("#inc").click("#inc");
    app.hover("#dec");
    app.save_svg("target/frames/counter-3.svg");
    println!("value = {}", app.text("value"));
}
