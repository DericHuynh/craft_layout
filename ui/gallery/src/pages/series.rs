//! One source drives a stacked plot, a line comparison and a data table.

use crate::ui::rx::{caption, card, card_title, heading};
use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx::{
    self,
    components::{Button, Chart, ChartScale, ChartWindow, RangeSlider},
};
use craft_ui::strings::KitMessage;

/// Labels and instructions for chart exploration.
#[messages]
pub enum SeriesMsg {
    #[text("Interactive charts")]
    Title,
    #[text("Tap a point or focus a chart and use the arrow keys to hear each value.")]
    Subtitle,
    #[text("Orders by channel")]
    Orders,
    #[text("Day")]
    Day,
    #[text("Day {0}")]
    Date(usize),
    #[text("Web")]
    Web,
    #[text("Store")]
    Store,
    #[text("Zoom in")]
    Closer,
    #[text("Zoom out")]
    Further,
    #[text("Earlier")]
    Earlier,
    #[text("Later")]
    Later,
    #[text("All days")]
    Reset,
    #[text("Days {0}–{1}")]
    Visible(usize, usize),
    #[text(
        "Select days with Shift and the arrow keys. Press Enter to zoom to your selection or 0 to reset."
    )]
    Hint,
    #[text("Daily orders")]
    Table,
    #[text("Compare channels")]
    Compare,
    #[text("The chart and table follow the same range.")]
    Linked,
}

use SeriesMsg as M;

type Record = (usize, u16, u16);
const DAYS: [Record; 12] = [
    (1, 45, 30),
    (2, 38, 40),
    (3, 54, 31),
    (4, 64, 48),
    (5, 42, 25),
    (6, 55, 50),
    (7, 70, 51),
    (8, 64, 39),
    (9, 62, 52),
    (10, 72, 45),
    (11, 54, 47),
    (12, 78, 62),
];
const LEN: usize = DAYS.len();

fn orders<'b>(window: rx::Input<'b, ChartWindow>) -> Chart<'b, Record> {
    Chart::bar(
        |_| DAYS.to_vec(),
        |_, row| M::Date(row.0),
        |row| row.1 as f32,
    )
    .series_label(M::Web)
    .series(M::Store, |row| row.2 as f32)
    .stacked()
    .bar_radius(4.0)
    .window(window)
}

fn controls<'b>(window: rx::Input<'b, ChartWindow>) -> rx::Element<'b> {
    let mut row = rx::row().flex_wrap().gap_2();
    for (closer, title) in [(true, M::Closer), (false, M::Further)] {
        row = row.child(
            Button::new(title)
                .icon(if closer { IconName::Plus } else { IconName::Minus })
                .outline()
                .with_size(Size::Small)
                .disabled(move |cx| cx[window].visible(LEN).len() == if closer { 1 } else { LEN })
                .on_click(move |cx| {
                    let range = cx[window].visible(LEN);
                    let center = range.start + range.len() / 2;
                    cx[window].zoom(LEN, center, closer);
                }),
        );
    }
    for (by, title) in [(-1, M::Earlier), (1, M::Later)] {
        row = row.child(
            Button::new(title)
                .icon(if by < 0 { IconName::ChevronLeft } else { IconName::ChevronRight })
                .outline()
                .with_size(Size::Small)
                .disabled(move |cx| {
                    let range = cx[window].visible(LEN);
                    if by < 0 {
                        range.start == 0
                    } else {
                        range.end == LEN
                    }
                })
                .on_click(move |cx| cx[window].pan(LEN, by)),
        );
    }
    row.child(
        Button::new(M::Reset)
            .ghost()
            .with_size(Size::Small)
            .on_click(move |cx| cx[window] = ChartWindow::all()),
    )
}

/// Explore a period in the plots or review the exact values in a table.
#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    let window = cx.input(ChartWindow::new(2, 6));
    let dates = Binding::split(
        move |cx| {
            let range = cx[window].visible(LEN);
            [(range.start + 1) as f32, range.end as f32]
        },
        move |cx, [first, last]| {
            let start = first as usize - 1;
            cx[window] = ChartWindow::new(start, last as usize - start);
        },
    );
    let range = RangeSlider::new(
        dates,
        [KitMessage::SelectionStart, KitMessage::SelectionEnd],
    )
    .range(1.0, LEN as f32)
    .label(M::Day)
    .label_thumbs_by_group();
    let bars = orders(window).label(M::Orders);
    let table = orders(window).label(M::Table).data_table(M::Day);
    let lines = Chart::line(
        |_| DAYS.to_vec(),
        |_, row| M::Date(row.0),
        |row| row.1 as f32,
    )
    .series_label(M::Web)
    .series(M::Store, |row| row.2 as f32)
    .scale(ChartScale::Fit)
    .label(M::Compare)
    .window(window);
    let visible = caption(
        rx::div()
            .role(craft_ui::a11y::Role::Status)
            .live()
            .child(rx::text(move |cx| {
                let range = cx[window].visible(LEN);
                M::Visible(range.start + 1, range.end)
            })),
    ).font_medium().tabular_nums();
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(
            card()
                .child(card_title(M::Orders, visible).flex_wrap())
                .child(controls(window))
                .child(range)
                .child(rx::div().h(px(230.0)).child(bars))
                .child(caption(rx::label(M::Hint))),
        )
        .child(
            rx::grid()
                .grid_cols(GridTemplate::auto_fill(Lu::px(380)))
                .gap_5()
                .child(
                    card()
                        .child(card_title(M::Table, rx::div()))
                        .child(rx::div().h(px(284.0)).tabular_nums().child(table))
                        .child(caption(rx::label(M::Linked))),
                )
                .child(
                    card()
                        .child(card_title(M::Compare, rx::div()))
                        .child(rx::div().h(px(284.0)).child(lines)),
                ),
        )
}
