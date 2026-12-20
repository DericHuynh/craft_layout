//! Run with `cargo run --example bound_counter`.
use craft_ui::{prelude::*, rx::components::Button};

struct Counter;

impl ValueView for Counter {
    type Value = i32;

    fn render(count: Bound<i32>) -> impl IntoView {
        row()
            .child(Button::new(Text::untranslated("Add")).on_press(move |cx| cx[count] += 1))
            .child(text(move |cx| Text::data(cx[count].to_string())))
    }
}

#[name(Id)]
enum Ids {
    Local,
    Shared,
    Observed,
    Reset,
}

fn main() {
    let mut app = Harness::rx(360., 320., |cx| {
        let count = cx.input(7);
        column()
            .child(div().id(Ids::Local).child(Counter::new(42)))
            .child(div().id(Ids::Shared).child(Counter::new(count)))
            .child(
                div()
                    .id(Ids::Observed)
                    .child(Counter::new(42).on_change(|_cx, value| {
                        println!("{value}");
                    })),
            )
            .child(
                Button::new(Text::untranslated("Reset shared count"))
                    .id(Ids::Reset)
                    .on_press(move |cx| cx[count] = 0),
            )
            .into()
    });
    assert!(app.text(Ids::Local).contains("42"));
    assert!(app.text(Ids::Shared).contains('7'));
    // Activate all three counters in keyboard order.
    for _ in 0..3 {
        app.press(Key::Tab).press(Key::Enter);
    }
    assert!(app.text(Ids::Local).contains("43"));
    assert!(app.text(Ids::Shared).contains('8'));
    app.click(Ids::Reset);
    assert!(app.text(Ids::Shared).contains('0'));
    assert!(app.text(Ids::Observed).contains("43"));
}
