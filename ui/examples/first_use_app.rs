//! Compare photo print quotes. Pin the price of one configuration, change
//! the print options, then restore the pinned configuration in one click.
//!
//! From `ui/`, run `cargo run --example first_use_app` for a headless demo
//! that writes `target/frames/first_use_app.svg`. Run
//! `cargo test --example first_use_app` for the phone and desktop tests.
//!
//! The example uses the default `std` and `font-inter` features for the
//! test harness, SVG export and bundled font. The style builders also need
//! `tailwind`, enabled for examples by the dev-dependency in `ui/Cargo.toml`.
//! In a sibling crate, add this dependency to Cargo.toml and adjust the path.
//!
//! ```toml
//! [dependencies]
//! craft_ui = { path = "../ui", features = ["tailwind"] }
//! ```
use craft_ui::{
    prelude::*,
    rx::components::{Button, Checkbox, Field, Select, Slider},
};

#[messages]
#[derive(Copy)]
enum Paper {
    #[text("5 × 7 in")]
    Small,
    #[text("8 × 10 in")]
    Medium,
    #[text("11 × 14 in")]
    Large,
}

#[messages]
enum Msg {
    #[text("Photo prints")]
    Title,
    #[text("Print size")]
    Size,
    #[text("Copies")]
    Copies,
    #[text("Mount on board (+$3 each)")]
    Mount,
    #[text("${0} per print")]
    Unit(u32),
    #[text("Total ${0}")]
    Total(u32),
    #[text("Pin quote")]
    Pin,
    #[text("Restore")]
    Restore,
    #[text("Pin a quote to compare prices.")]
    Hint,
    #[text("Pinned · {0} at {1} · ${2}")]
    Pinned(u32, Paper, u32),
    #[text("Pinned · {0} at {1} · mounted · ${2}")]
    Mounted(u32, Paper, u32),
}

#[derive(Model, Copy, Clone, PartialEq)]
struct Quote {
    paper: Paper,
    copies: f32,
    mounted: bool,
}

// These methods also work on pinned, owned quotes. On a live model they
// compose as rules. Changing the number of copies leaves unit_price alone.
#[computed]
impl Quote {
    fn unit_price(&self) -> u32 {
        let print = match self.paper {
            Paper::Small => 4,
            Paper::Medium => 8,
            Paper::Large => 12,
        };
        print + if self.mounted { 3 } else { 0 }
    }

    fn total(&self) -> u32 {
        self.copies as u32 * self.unit_price()
    }
}

#[view]
fn print_shop(cx: &mut Ui) {
    let quote = cx.model(Quote {
        paper: Paper::Small,
        copies: 1.,
        mounted: false,
    });
    let unit_price = quote.unit_price();
    let total = cx.derive(quote.total());
    let pinned = cx.input(None::<Quote>);
    let same = cx.derive(move |cx| cx[pinned] == Some(cx[quote]));

    column()
        .max_w(px(400.))
        .mx_auto()
        .p_6()
        .gap_4()
        .bg(ColorToken::Background)
        .child(label(Msg::Title).text_2xl().font_bold())
        .child(
            Field::labelled(Msg::Size).control(
                Select::new(quote.paper.optional())
                    .items(Paper::ALL)
                    .w_full(),
            ),
        )
        .child(
            Slider::new(quote.copies)
                .visible_label(Msg::Copies)
                .range(1., 20.)
                .step(1.)
                .show_value(),
        )
        .child(Checkbox::new(quote.mounted).label(Msg::Mount))
        .child(
            column()
                .rounded_lg()
                .p_4()
                .gap_1()
                .bg(ColorToken::Muted)
                .child(text(move |cx| Msg::Unit(unit_price(cx))).text_sm())
                .child(
                    text(move |cx| Msg::Total(cx[total]))
                        .text_xl()
                        .font_semibold(),
                ),
        )
        .child(
            row()
                .gap_2()
                .child(
                    Button::new(Msg::Pin)
                        .primary()
                        .disabled_by(same)
                        .on_press(move |cx| cx[pinned] = Some(cx[quote])),
                )
                .child(
                    Button::new(Msg::Restore)
                        .outline()
                        .disabled(move |cx| cx[pinned].is_none() || cx[same])
                        .on_press(move |cx| {
                            if let Some(previous) = cx[pinned] {
                                cx[quote] = previous;
                            }
                        }),
                ),
        )
        .child(
            text(move |cx| match cx[pinned] {
                Some(q) if q.mounted => Msg::Mounted(q.copies as u32, q.paper, q.total()),
                Some(q) => Msg::Pinned(q.copies as u32, q.paper, q.total()),
                None => Msg::Hint,
            })
            .text_sm(),
        )
}

fn main() {
    let mut app = Harness::rx(390., 510., print_shop);
    app.click(Role::Button.named(Msg::Pin))
        .click(Role::Combobox.named(Msg::Size))
        .click(Role::Option.named(Paper::Medium))
        .click(Role::Checkbox.named(Msg::Mount))
        .save_svg("target/frames/first_use_app.svg");
    println!("Saved the comparison to target/frames/first_use_app.svg");
}

#[cfg(test)]
#[ui_test]
#[devices(phone, desktop)]
#[themes(light, dark)]
fn restore_print_quote(app: &mut TestApp) {
    app.mount(print_shop);
    app.expect_accessible();
    app.button(Msg::Restore).expect_state(State::Disabled, true);
    app.expect_message(Msg::Hint);
    app.expect_message(Msg::Total(4));
    assert!(app.harness().exists("Total $4"));

    app.combobox(Msg::Size).expect_value("5 × 7 in").click();
    app.control(Role::Option, Paper::Medium).click();
    app.control(Role::Slider, Msg::Copies).press(Key::Right);
    app.checkbox(Msg::Mount).click();
    app.expect_message(Msg::Total(22));
    assert!(app.harness().exists("Total $22"));
    app.button(Msg::Pin)
        .click()
        .expect_state(State::Disabled, true);
    app.expect_no_message(Msg::Hint);

    app.combobox(Msg::Size).expect_value("8 × 10 in").click();
    app.control(Role::Option, Paper::Large).click();
    app.combobox(Msg::Size).expect_value("11 × 14 in");
    app.control(Role::Slider, Msg::Copies).press(Key::Home);
    app.checkbox(Msg::Mount).click();
    app.expect_message(Msg::Total(12));
    app.expect_message(Msg::Mounted(2, Paper::Medium, 22));
    assert!(app.harness().exists("Total $12"));
    assert!(
        app.harness()
            .exists("Pinned · 2 at 8 × 10 in · mounted · $22")
    );
    app.expect_no_overflow();
    app.expect_no_text_overlap();

    app.button(Msg::Restore).press(Key::Enter);
    app.expect_message(Msg::Total(22));
    app.expect_no_message(Msg::Total(12));
    assert!(app.harness().exists("Total $22"));
    app.combobox(Msg::Size).expect_value("8 × 10 in");
    app.checkbox(Msg::Mount).expect_state(State::Checked, true);
    app.button(Msg::Restore).expect_state(State::Disabled, true);
    app.expect_accessible();

    app.control(Role::Slider, Msg::Copies).press(Key::Right);
    app.expect_message(Msg::Total(33));
    assert!(app.harness().exists("Total $33"));
    app.button(Msg::Restore)
        .expect_state(State::Disabled, false);
}
