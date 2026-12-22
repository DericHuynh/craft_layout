use crate::{
    domain::{Booking, state::Office},
    words::{Ids, Msg},
};
use craft_ui::{
    intl::fold,
    prelude::*,
    rx::components::{Button, Table, TextInput},
};
use std::cmp::Reverse;

pub type Sales<'b> = Keyed<'b, u32, Booking>;

fn metric<'b>(title: Msg, id: Ids, value: Element<'b>) -> Element<'b> {
    column()
        .gap_1()
        .p_4()
        .rounded_lg()
        .bg(ColorToken::Muted)
        .flex_1()
        .child(label(title).text_sm())
        .child(value.id(id).font_bold().text_2xl())
}

pub fn report<'b>(
    cx: &mut Ui<'b>,
    desk: ModelHandle<'b, Office>,
    sales: Sales<'b>,
    query: Input<'b, String>,
    released: Input<'b, Option<Booking>>,
) -> Element<'b> {
    let sold = cx.sum(sales, |_, b| b.cart.quantity());
    let gross = cx.sum(sales, |_, b| b.paid);
    let fund = cx.sum(sales, |_, b| b.cart.donation());
    let needle = cx.derive(move |cx| fold(cx[query].trim()));
    let shown = cx.select(sales, move |cx, b| {
        let q = &cx[needle];
        (q.is_empty() || fold(&b.guest).contains(q) || b.id.to_string().contains(q))
            .then_some(Reverse(b.id))
    });
    let picked = cx.derive(move |cx| shown.get(cx, &cx[desk.selected]?).cloned());
    let confirming = cx.derive(move |cx| {
        cx[picked]
            .as_ref()
            .is_some_and(|b| cx[desk.pending_cancel] == Some(b.id))
    });
    let cancelable = cx.derive(move |cx| cx[picked].is_some() && !cx[confirming]);
    let can_restore = cx.derive(released.project(Option::is_some));
    let conflict = cx.derive(move |cx| {
        cx[released]
            .as_ref()
            .is_some_and(|b| b.cart.overlaps(&cx[desk.cart]))
    });

    let table = Table::new(shown)
        .label(Msg::Bookings)
        .selection(desk.selected)
        .behavior(craft_ui::rx::collection::Behavior::Replace)
        .disallow_empty()
        .on_change(move |cx, _| cx[desk.pending_cancel] = None)
        .column(|c| {
            c.text(Msg::Number, |_, b| Text::data(b.id.to_string()))
                .sort_by_key(|b| b.id)
                .width(px(104.))
        })
        .column(|c| {
            c.text(Msg::Guest, |_, b| Text::data(b.guest.clone()))
                .sort_by_key(|b| fold(&b.guest))
                .width(px(152.))
                .flex(1.)
                .row_header()
        })
        .column(|c| c.text(Msg::Class, |_, b| b.cart.ticket).width(px(135.)))
        .column(|c| {
            c.text(Msg::Seats, |_, b| Text::data(b.cart.seat_list()))
                .width(px(180.))
                .flex(0.5)
        })
        .column(|c| {
            c.text(Msg::Paid, |_, b| Msg::Money(b.paid))
                .align(Align::End)
                .sort_by_key(|b| b.paid)
                .width(px(100.))
        })
        .empty(Msg::EmptyList);

    let selection = row()
        .items_center()
        .gap_3()
        .child(
            text(move |cx| match &cx[picked] {
                Some(b) => Msg::Booked(b.id, b.guest.clone()),
                None => Msg::NoGuest,
            })
            .id(Ids::LedgerDetails)
            .flex_1()
            .truncate()
            .font_semibold(),
        )
        .child(
            Button::new(Msg::Cancel)
                .outline()
                .on_press(move |cx| {
                    cx[desk.pending_cancel] = cx[desk.selected];
                })
                .visible_if(cancelable),
        )
        .child(
            row()
                .gap_2()
                .items_center()
                .children((
                    text(move |cx| Msg::Confirm(cx[picked].as_ref().map_or(0, |b| b.paid)))
                        .text_sm(),
                    Button::new(Msg::Keep)
                        .outline()
                        .on_press(move |cx| cx[desk.pending_cancel] = None),
                    Button::new(Msg::Release).primary().on_press(move |cx| {
                        let Some(b) = cx[picked].clone() else { return };
                        if cx[desk.pending_cancel] != Some(b.id) {
                            return;
                        }
                        cx.remove(sales, &b.id);
                        cx[released] = Some(b);
                        cx[desk.pending_cancel] = None;
                        cx[desk.selected] = None;
                    }),
                ))
                .visible_if(confirming),
        );

    column().gap_4().children((
        row().gap_4().children((
            metric(
                Msg::TicketsSold,
                Ids::Sold,
                text(move |cx| Text::data(cx[sold].to_string())),
            ),
            metric(
                Msg::Gross,
                Ids::Gross,
                text(move |cx| Msg::Money(cx[gross])),
            ),
            metric(
                Msg::Donations,
                Ids::Donations,
                text(move |cx| Msg::Money(cx[fund])),
            ),
        )),
        row().gap_3().items_center().children((
            div().flex_1().child(
                TextInput::new(query)
                    .search()
                    .on_change(move |cx, _| cx[desk.pending_cancel] = None)
                    .label(Msg::Search)
                    .placeholder(Msg::Query),
            ),
            text(move |cx| Msg::Results(shown.len(cx)))
                .text_sm()
                .id(Ids::Results),
            Button::new(Msg::Undo)
                .outline()
                .disabled_by(conflict)
                .on_press(move |cx| {
                    if cx[conflict] {
                        return;
                    }
                    if let Some(b) = cx[released].take() {
                        cx[desk.selected] = Some(b.id);
                        cx[desk.pending_cancel] = None;
                        cx[query].clear();
                        cx.insert(sales, b.id, b);
                    }
                })
                .visible_if(can_restore),
        )),
        label(Msg::Conflict).text_sm().visible_if(conflict),
        div()
            .h(px(282.))
            .rounded_lg()
            .border_1()
            .border_color(Sides::ALL, ColorToken::Border)
            .overflow_hidden()
            .child(table),
        super::panel().child(selection),
    ))
}
