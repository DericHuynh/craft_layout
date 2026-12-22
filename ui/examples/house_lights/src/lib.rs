//! House Lights, a single-performance box office.

/// Keep the watcher alive for the lifetime of the desktop window.
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
pub fn watch() -> Result<craft_ui::hot::AutoWatcher, String> {
    craft_ui::hot::automatic!()
}

pub mod domain;
mod ledger;
mod seating;
pub mod words;

use craft_ui::{
    prelude::*,
    rx::{
        self,
        components::{Button, ButtonGroup, Checkbox, Field, Select, TextInput},
    },
};
use domain::{
    Booking, Ticket,
    state::{Cart, Office},
};
use words::{Ids, Msg};

fn panel<'b>() -> Element<'b> {
    column()
        .p_5()
        .gap_4()
        .rounded_xl()
        .border_1()
        .border_color(Sides::ALL, ColorToken::Border)
}

/// The same live view is mounted in the desktop host and checked headless tests.
#[view]
pub fn app<'b>(cx: &mut rx::Ui<'b>) {
    let sales = cx.keyed::<u32, Booking>();
    for booking in domain::seed() {
        cx.insert(sales, booking.id, booking);
    }
    let desk = cx.model(Office {
        selected: Some(105),
        ..Office::default()
    });
    let draft = cx.input(String::new());
    let query = cx.input(String::new());
    let released = cx.input(None::<Booking>);
    let next = cx.input(106u32);
    let last = cx.input(None::<u32>);
    let sell = cx.derive(move |cx| !cx[desk.ledger]);
    let units = cx.derive(desk.cart.quantity());
    let extra = cx.derive(desk.cart.extras());
    let total = cx.derive(move |cx| cx[units].checked_mul(24u64)?.checked_add(cx[extra]));
    let selected = desk.cart.seat_list();

    let reserve = move |cx: &mut rx::Ctx<'b>| {
        let guest = String::from(cx[draft].trim());
        if guest.is_empty() || cx[units] == 0 {
            return;
        }
        let Some(paid) = cx[total] else { return };
        let cart = cx[desk.cart].clone();
        if cx.iter(sales).any(|(_, b)| b.cart.overlaps(&cart)) {
            return;
        }
        if cx[released]
            .as_ref()
            .is_some_and(|b| b.cart.overlaps(&cart))
        {
            cx[released] = None;
        }
        let id = cx[next];
        cx[next] += 1;
        cx.insert(
            sales,
            id,
            Booking {
                id,
                guest,
                cart,
                paid,
            },
        );
        cx[desk.selected] = Some(id);
        cx[desk.pending_cancel] = None;
        cx[last] = Some(id);
        cx[query].clear();
        cx[desk.cart] = Cart::default();
        cx[draft].clear();
    };

    let charges = rx::row()
        .items_center()
        .gap_2()
        .child(label(Msg::Due).id(Ids::Due).font_medium())
        .child(
            text(move |cx| cx[total].map_or(Msg::Unavailable, Msg::Money))
                .id(Ids::Total)
                .text_2xl()
                .font_bold(),
        );

    let cart = panel()
        .width(302.)
        .child(
            row()
                .items_center()
                .justify_between()
                .child(label(Msg::Order).text_xl().font_semibold())
                .child(
                    Button::new(Msg::Clear)
                        .compact()
                        .ghost()
                        .on_press(move |cx| {
                            cx[desk.cart] = Cart::default();
                            cx[draft].clear();
                            cx[last] = None;
                        }),
                ),
        )
        .child(
            column()
                .rounded_lg()
                .gap_1()
                .p_3()
                .bg(ColorToken::Muted)
                .child(
                    text(move |cx| Msg::Quantity(cx[units]))
                        .id(Ids::Quantity)
                        .text_sm(),
                )
                .child(
                    text(move |cx| {
                        if cx[units] == 0 {
                            Text::from(Msg::Empty)
                        } else {
                            Text::data(selected(cx))
                        }
                    })
                    .id(Ids::Selected)
                    .font_semibold()
                    .text_sm(),
                ),
        )
        .child(
            Field::new(
                Msg::Guest,
                TextInput::new(draft)
                    .id(Ids::Guest)
                    .placeholder(Msg::NameHint)
                    .on_submit(move |cx| reserve(cx)),
            )
            .required(),
        )
        .child(
            row()
                .items_center()
                .justify_between()
                .child(label(Msg::Class))
                .child(
                    Select::new(desk.cart.ticket.optional())
                        .id(Ids::TicketClass)
                        .items(Ticket::ALL)
                        .accessibility_label(Msg::Class)
                        .width(158.),
                ),
        )
        .child(
            Checkbox::new(desk.cart.donate)
                .id(Ids::AddDonation)
                .label(Msg::Donate),
        )
        .child(charges)
        .child(
            Button::new(Msg::Reserve)
                .primary()
                .id(Ids::Book)
                .disabled(move |cx| {
                    cx[units] == 0 || cx[draft].trim().is_empty() || cx[total].is_none()
                })
                .on_press(move |cx| reserve(cx)),
        )
        .child(
            text(move |cx| match cx[last].and_then(|id| cx.get(sales, &id)) {
                Some(b) => Text::from(Msg::Booked(b.id, b.guest.clone())),
                None => Text::default(),
            })
            .id(Ids::Notice)
            .text_sm()
            .font_medium()
            .truncate(),
        );

    column()
        .max_width(1112.)
        .mx_auto()
        .gap_5()
        .p_6()
        .bg(ColorToken::Background)
        .children((
            row().items_center().justify_between().children((
                label(Msg::Theatre).text_xl().font_bold(),
                ButtonGroup::new()
                    .selected(desk.ledger)
                    .on_change(move |cx, _| cx[desk.pending_cancel] = None)
                    .outline()
                    .option(false, Button::new(Msg::Sell))
                    .option(true, Button::new(Msg::Ledger)),
            )),
            row()
                .rounded_xl()
                .p_5()
                .bg(rgb(0x272044))
                .items_center()
                .justify_between()
                .children((
                    label(Msg::Performance)
                        .text_color(rgb(0xffdf96))
                        .text_2xl()
                        .font_bold(),
                    label(Msg::Schedule).text_color(rgb(0xf8f6ff)).text_sm(),
                )),
            row()
                .gap_4()
                .items_start()
                .child(seating::map(cx, desk, sales))
                .child(cart)
                .visible_if(sell),
            ledger::report(cx, desk, sales, query, released).visible_if(desk.ledger),
        ))
}
