//! The checkout from structured_components using owned data and inferred scopes.
//! Run with `cargo run --example owned_components`.
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, TextInput};

#[name(Id)]
enum Ids {
    Shipping,
    Billing,
    ToggleBilling,
    Reset,
    Submit,
    Status,
}

struct Checkout {
    shipping: String,
    billing: String,
}

// Rust infers the result scope from the input. Each mount has its own field
// state, while the address itself belongs to the checkout.
fn address(value: Input<String>, id: Ids, caption: Text) -> impl ScopedViewBuilder {
    move |_| TextInput::new(value).id(id).label(caption).into()
}

impl Checkout {
    fn render(self) -> impl ViewBuilder {
        move |cx| {
            let shipping = cx.input(self.shipping);
            let billing = cx.input(self.billing);
            let open = cx.input(true);
            let submitted = cx.input(false);
            let valid = cx.derive(move |cx| {
                !cx[shipping].trim().is_empty() && !cx[billing].trim().is_empty()
            });

            column()
                .gap_4()
                .p_4()
                .child(address(
                    shipping,
                    Ids::Shipping,
                    Text::untranslated("Shipping address"),
                ))
                .child(
                    Button::new(Text::untranslated("Toggle billing"))
                        .id(Ids::ToggleBilling)
                        .on_press(move |cx| cx[open] = !cx[open]),
                )
                .child(show(move |cx| cx[open]).then(move |_| {
                    address(billing, Ids::Billing, Text::untranslated("Billing address")).into()
                }))
                .child(
                    Button::new(Text::untranslated("Place order"))
                        .id(Ids::Submit)
                        .disabled(move |cx| !cx[valid])
                        .on_press(move |cx| cx[submitted] = true),
                )
                .child(
                    Button::new(Text::untranslated("Reset"))
                        .id(Ids::Reset)
                        .on_press(move |cx| {
                            cx[shipping].clear();
                            cx[billing].clear();
                            cx[submitted] = false;
                        }),
                )
                .child(
                    text(move |cx| {
                        Text::untranslated(if cx[submitted] {
                            "Order placed"
                        } else if cx[valid] {
                            "Ready"
                        } else {
                            "Enter both addresses"
                        })
                    })
                    .id(Ids::Status),
                )
                .into()
        }
    }
}

fn main() {
    let checkout = Checkout {
        shipping: "1 Main Street".into(),
        billing: String::new(),
    };
    let mut app = Harness::component(400., 400., checkout.render());
    app.click(Ids::Submit);
    assert_eq!(app.text(Ids::Status), "Enter both addresses");
    app.click(Ids::Billing).type_text("2 Main Street");
    assert_eq!(app.text(Ids::Status), "Ready");
    app.click(Ids::ToggleBilling);
    assert!(!app.exists(Ids::Billing));
    app.click(Ids::ToggleBilling).click(Ids::Submit);
    assert_eq!(app.text(Ids::Status), "Order placed");
    app.click(Ids::Reset).click(Ids::Submit);
    assert_eq!(app.text(Ids::Status), "Enter both addresses");
}
