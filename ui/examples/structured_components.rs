//! Two forms expose read-only validation to their parent. Their state survives
//! hiding a form; its view may be rebuilt without reallocating its inputs.
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, TextInput};

#[name(Id)]
enum Ids { Address(u8), ToggleBilling, Reset, Submit, Status }

mod address {
    use super::*;

    #[view]
    pub struct AddressForm {
        id: u8,
        address: Input<String>,
        pub valid: Derived<bool>,
    }

    #[view]
    impl AddressForm {
        pub fn new(cx: &mut Ui, id: u8) -> Self {
            let address = cx.input(String::new());
            let valid = cx.derive(move |cx| !cx[address].trim().is_empty());
            Self { id, address, valid }
        }

        pub fn clear(self, cx: &mut Ui) {
            cx[self.address].clear();
        }

    }

    #[view]
    impl Component for AddressForm {
        fn view(self, _cx: &mut Ui) -> impl IntoView {
            TextInput::new(self.address)
                .id(Ids::Address(self.id))
                .label(Text::untranslated(if self.id == 0 { "Shipping address" } else { "Billing address" }))
        }
    }
}

use address::AddressForm;

#[view]
struct Checkout {
    shipping: AddressForm<'_>,
    billing: AddressForm<'_>,
    billing_open: Input<bool>,
    submitted: Input<bool>,
}

#[view]
impl Checkout {
    fn new(cx: &mut Ui) -> Self {
        Self {
            shipping: AddressForm::new(cx, 0),
            billing: AddressForm::new(cx, 1),
            billing_open: cx.input(true),
            submitted: cx.input(false),
        }
    }

}

#[view]
impl Component for Checkout {
    fn view(self, _cx: &mut Ui) -> impl IntoView {
        column().gap_4().p_4()
            .child(self.shipping)
            .child(Button::new(Text::untranslated("Toggle billing")).id(Ids::ToggleBilling)
                .on_click(move |cx| cx[self.billing_open] = !cx[self.billing_open]))
            .child(show(move |cx| cx[self.billing_open])
                .then(move |_| self.billing.into_view()))
            .child(Button::new(Text::untranslated("Place order")).id(Ids::Submit)
                .disabled(move |cx| !cx[self.shipping.valid] || !cx[self.billing.valid])
                .on_click(move |cx| cx[self.submitted] = true))
            .child(Button::new(Text::untranslated("Reset")).id(Ids::Reset)
                .on_click(move |cx| {
                    self.shipping.clear(cx);
                    self.billing.clear(cx);
                    cx[self.submitted] = false;
                }))
            .child(text(move |cx| Text::untranslated(
                if cx[self.submitted] { "Order placed" }
                else if cx[self.shipping.valid] && cx[self.billing.valid] { "Ready" }
                else { "Enter both addresses" }
            )).id(Ids::Status))
    }
}

#[view]
fn app(cx: &mut Ui) -> View {
    Checkout::new(cx).into()
}

fn main() {
    let mut app = Harness::rx(400.0, 400.0, app);
    app.click(Ids::Submit);
    assert_eq!(app.text(Ids::Status), "Enter both addresses");
    app.click(Ids::Address(0)).type_text("1 Main Street");
    app.click(Ids::Address(1)).type_text("2 Main Street");
    assert_eq!(app.text(Ids::Status), "Ready");
    app.click(Ids::ToggleBilling);
    assert!(!app.exists(Ids::Address(1)));
    assert_eq!(app.text(Ids::Status), "Ready");
    app.click(Ids::ToggleBilling).click(Ids::Submit);
    assert_eq!(app.text(Ids::Status), "Order placed");
    app.click(Ids::Reset);
    assert_eq!(app.text(Ids::Status), "Enter both addresses");
    app.click(Ids::Submit);
    assert_eq!(app.text(Ids::Status), "Enter both addresses");
}
