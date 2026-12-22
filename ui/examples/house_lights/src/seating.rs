use crate::{
    domain::{Booking, CAPACITY, COLUMNS, ROWS, seat_name, state::Office},
    words::{Ids, Msg},
};
use craft_ui::{prelude::*, rx};
use std::collections::BTreeSet;

const CHOSEN: u32 = 0x6340bc;
const TAKEN: u32 = 0xe3e3ec;
const OUTLINE: u32 = 0x9c9cb2;

fn legend<'b>(color: u32, name: Msg) -> Element<'b> {
    row()
        .gap_2()
        .items_center()
        .child(
            div()
                .size_3()
                .rounded_sm()
                .border_1()
                .border_color(Sides::ALL, rgb(OUTLINE))
                .bg(rgb(color)),
        )
        .child(label(name).text_sm())
}

pub fn map<'b>(
    cx: &mut Ui<'b>,
    desk: ModelHandle<'b, Office>,
    bookings: Keyed<'b, u32, Booking>,
) -> Element<'b> {
    let occupied = cx.derive(move |cx| {
        cx.iter(bookings)
            .flat_map(|(_, b)| b.cart.seats.iter().copied())
            .collect::<BTreeSet<_>>()
    });
    let full = cx.derive(desk.cart.full());
    let seat = move |i| {
        let chosen = move |cx: &Ctx<'b>| cx[desk.cart.seats].contains(&i);
        let blocked = move |cx: &Ctx<'b>| cx[occupied].contains(&i) || (cx[full] && !chosen(cx));
        rx::button()
            .id(Ids::Seat(i))
            .aria_label(Msg::Seat(seat_name(i)))
            .state(State::Checked, chosen)
            .state(State::Disabled, blocked)
            .tab_stop(move |cx| !blocked(cx))
            .flex_1()
            .h_10()
            .rounded_md()
            .border_1()
            .items_center()
            .justify_center()
            .text_sm()
            .font_semibold()
            .style_with(move |cx, style| {
                if chosen(cx) {
                    style
                        .bg(rgb(CHOSEN))
                        .border_color(Sides::ALL, rgb(CHOSEN))
                        .text_color(rgb(0xffffff))
                } else if cx[occupied].contains(&i) {
                    style
                        .bg(rgb(TAKEN))
                        .border_color(Sides::ALL, rgb(TAKEN))
                        .text_color(rgb(0x515164))
                } else {
                    style
                        .bg(rgb(0xffffff))
                        .border_color(Sides::ALL, rgb(OUTLINE))
                        .text_color(rgb(0x322557))
                }
            })
            .when(State::Hover, |s| s.border_color(Sides::ALL, rgb(CHOSEN)))
            .when(State::FocusVisible, |s| s.outline(2., rgb(0x9773ee)))
            .child(label(Text::data(seat_name(i))))
            .on(Click, move |cx, _| {
                if !blocked(cx) {
                    cx[desk.cart].toggle(i);
                }
            })
    };
    let bank = move |first| {
        row()
            .flex_1()
            .gap_2()
            .children((first..first + COLUMNS / 2).map(seat))
    };
    super::panel().flex_1().gap_5().children((
        row().items_center().justify_between().children((
            label(Msg::Map).font_semibold().text_xl(),
            text(move |cx| Msg::Available(CAPACITY - cx[occupied].len()))
                .id(Ids::Available)
                .text_sm(),
        )),
        column()
            .mx_8()
            .py_2()
            .rounded_md()
            .bg(rgb(0x272044))
            .text_color(rgb(0xffdb91))
            .child(label(Msg::Stage).text_center().text_sm().font_semibold()),
        column().gap_2().children((0..ROWS).map(move |r| {
            row()
                .gap_5()
                .children((bank(r * COLUMNS), bank(r * COLUMNS + COLUMNS / 2)))
        })),
        row().items_center().justify_center().gap_5().children((
            legend(0xffffff, Msg::Open),
            legend(CHOSEN, Msg::Chosen),
            legend(TAKEN, Msg::Sold),
        )),
        text(move |cx| {
            if cx[full] {
                Msg::AtLimit
            } else {
                Msg::LimitHint
            }
        })
        .text_sm()
        .text_center()
        .text_color(ColorToken::MutedForeground),
    ))
}
