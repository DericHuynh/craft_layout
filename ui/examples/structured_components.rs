//! Two forms expose read-only validation to their parent. Their state survives
//! hiding a form; its view may be rebuilt without reallocating its inputs.
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, TextInput};

#[name(Id)]
enum Ids { Address(u8), ToggleBilling, Reset, Submit, Status }

mod address {
    use super::*;

    #[derive(Clone, Copy)]
    pub struct AddressForm<'b> {
        id: u8,
        address: Input<'b, String>,
        pub valid: Derived<'b, bool>,
    }

    impl<'b> AddressForm<'b> {
        pub fn new(cx: &mut Ui<'b>, id: u8) -> Self {
            let address = cx.input(String::new());
            let valid = cx.derive(move |cx| !cx[address].trim().is_empty());
            Self { id, address, valid }
        }

        pub fn clear(self, cx: &mut Ui<'b>) {
            cx[self.address].clear();
        }

    }

    impl<'b> Component<'b> for AddressForm<'b> {
        fn view(self, _cx: &mut Ui<'b>) -> impl IntoView<'b> {
            TextInput::new(self.address)
                .id(Ids::Address(self.id))
                .label(Text::untranslated(if self.id == 0 { "Shipping address" } else { "Billing address" }))
        }
    }
}

use address::AddressForm;

#[derive(Clone, Copy)]
struct Checkout<'b> {
    shipping: AddressForm<'b>,
    billing: AddressForm<'b>,
    billing_open: Input<'b, bool>,
    submitted: Input<'b, bool>,
}

impl<'b> Checkout<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        Self {
            shipping: AddressForm::new(cx, 0),
            billing: AddressForm::new(cx, 1),
            billing_open: cx.input(true),
            submitted: cx.input(false),
        }
    }

}

impl<'b> Component<'b> for Checkout<'b> {
    fn view(self, _cx: &mut Ui<'b>) -> impl IntoView<'b> {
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

fn app<'b>(cx: &mut Ui<'b>) -> View<'b> {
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
