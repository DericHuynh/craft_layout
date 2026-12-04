//! A responsive grid of animated stat tiles, a chart drawn on a canvas,
//! and a card that keeps a dark theme of its own.

use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Shuffle,
    Tiles,
}

impl Names<kind::Id> for Ids {}

craft_ui::messages! {
/// What the Dashboard page says.
pub enum DashboardMsg in dashboard_msg_views {
    Title => "Dashboard",
    Subtitle => "Tiles reflow with their container's width, values ease to new targets, and the chart redraws from a memo.",
    Shuffle => "Shuffle data",
    Revenue => "Revenue",
    ActiveUsers => "Active users",
    ResponseTime => "Response time",
    Uptime => "Uptime",
    Thousands(u32) => "{0}k$",
    Count(u32) => "{0}",
    Millis(u32) => "{0}ms",
    Percent(u32) => "{0}%",
    MonthlyVolume => "Monthly volume",
    TwelveMonths => "12 months",
    AboveTarget => "Above target",
    BelowTarget => "Below target",
    Deploys => "Deploys",
    Healthy => "Healthy",
    OwnTheme => "This card keeps a dark theme of its own: a theme scope.",
    Api => "api",
    Web => "web",
    Worker => "worker",
}
}

use DashboardMsg as M;


struct Metric {
    label: DashboardMsg,
    icon: IconName,
    /// The value with its unit.
    unit: fn(u32) -> DashboardMsg,
    /// The tile's bar is the value as a share of this.
    goal: f32,
}

const METRICS: [Metric; 4] = [
    Metric { label: M::Revenue, icon: IconName::CreditCard, unit: M::Thousands, goal: 120.0 },
    Metric { label: M::ActiveUsers, icon: IconName::User, unit: M::Count, goal: 9000.0 },
    Metric { label: M::ResponseTime, icon: IconName::Clock, unit: M::Millis, goal: 400.0 },
    Metric { label: M::Uptime, icon: IconName::TrendingUp, unit: M::Percent, goal: 100.0 },
];

/// A deterministic shuffle: the same seed gives the same numbers.
fn noise(seed: u32, i: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) ^ i.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x % 10_000) as f32 / 10_000.0
}

/// The page on the new API (`craft_ui::rx`).
pub fn page<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use crate::ui::rx::{card, card_title, heading};
    use rx::components::{Button, Tag};
    let seed = cx.input(7u32);
    // One series of twelve months, derived from the seed.
    let series = cx.derive(move |cx| (0..12).map(|month| 30.0 + 70.0 * noise(cx[seed], month)).collect::<Vec<f32>>());
    // A container query is a rule over the grid's own size: as many
    // columns as its width fits.
    let size = cx.bounds_cell();
    let mut tiles = rx::grid().id(Ids::Tiles).gap_4().bounds(size)
        .style_with(move |cx, s| { let w = cx[size].width; s.grid_cols(if w > 860.0 { 4 } else if w > 440.0 { 2 } else { 1 }) });
    for (i, metric) in METRICS.iter().enumerate() {
        tiles = tiles.child(stat_tile(cx, metric, move |cx| 0.35 + 0.6 * noise(cx[seed], 100 + i as u32)));
    }
    rx::div()
        .gap_6()
        .child(
            rx::row().items_center()
                .justify_between()
                .child(heading(M::Title, M::Subtitle))
                .child(Button::new(M::Shuffle).id(Ids::Shuffle).icon(IconName::Refresh).primary().on_click(move |cx| cx[seed] += 1)),
        )
        .child(tiles)
        // The chart beside the deploys card, or above it when the two do
        // not fit side by side (a phone): each then fills its line.
        .child(
            rx::row()
                .gap_4()
                .items_start()
                .flex_wrap()
                .item(card().child(card_title(M::MonthlyVolume, Tag::new(M::TwelveMonths).info())).child(chart(series)), |it| it.grow(3.0).flex_basis(px(320.0)))
                .item(rx::div().child(dark_card()), |it| it.flex_1().flex_basis(px(288.0))),
        )
        .into()
}

/// A tile whose number and bar ease to `share` of the metric's goal.
fn stat_tile<'b>(cx: &mut rx::Ui<'b>, metric: &'static Metric, share: impl Fn(&rx::Ctx) -> f32 + 'b) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card};
    let share = cx.derive(share);
    let eased = cx.animated(move |cx| cx[share], 500.0);
    let rising = move |cx: &rx::Ctx| cx[share] >= 0.6;
    card()
        .gap_2()
        .child(
            rx::row().items_center()
                .justify_between()
                .child(caption(rx::label(metric.label.clone())))
                .child(rx::icon(metric.icon).size(Axes::BOTH, px(16.0)).text_color(colors().muted_foreground)),
        )
        .child(rx::div().text_2xl().font_bold().child(rx::text(move |cx| (metric.unit)((cx[eased] * metric.goal + 0.5) as u32))))
        .child(rx::div().h_2().w_full().rounded_full().bg(colors().muted).child(rx::div().h_full().rounded_full().bg(linear_gradient(90.0, rgb(0x6366f1), rgb(0x22d3ee))).style_with(move |cx, s| s.w(relative(cx[eased])))))
        .child(
            rx::row().items_center()
                .gap_1()
                .style_with(move |cx, s| s.text_color(if rising(cx) { colors().success } else { colors().danger }))
                .child(rx::show(move |cx| rising(cx)).then(|_| rx::icon(IconName::TrendingUp).size(Axes::BOTH, px(14.0)).into()))
                .child(rx::show(move |cx| !rising(cx)).then(|_| rx::icon(IconName::TrendingDown).size(Axes::BOTH, px(14.0)).into()))
                .child(rx::div().text_xs().child(rx::text(move |cx| if rising(cx) { M::AboveTarget } else { M::BelowTarget }))),
        )
}

/// Bars painted from the series; they repaint when it or the size change.
fn chart<'b>(series: &'b rx::Derived<'static, Vec<f32>>) -> rx::Element<'b> {
    rx::div().h_48().w_full().paint(move |cx, c, bounds| {
        let values = &cx[series];
        let gap = 8.0;
        let width = (bounds.width - gap * (values.len() as f32 - 1.0)) / values.len() as f32;
        for (i, value) in values.iter().enumerate() {
            let height = bounds.height * value / 100.0;
            let x = i as f32 * (width + gap);
            c.move_to(x, bounds.height)
                .line_to(x, bounds.height - height)
                .line_to(x + width, bounds.height - height)
                .line_to(x + width, bounds.height)
                .close()
                .fill(if i % 3 == 2 { rgb(0xec4899) } else { rgb(0x6366f1) });
        }
    })
}

/// A subtree with its own theme: dark here whatever the window's is.
fn dark_card<'b>() -> rx::View<'b> {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::{Kbd, Tag};
    let mut c = card()
        .child(card_title(M::Deploys, Tag::new(M::Healthy).success()))
        .child(caption(rx::label(M::OwnTheme)));
    for service in [M::Api, M::Web, M::Worker] {
        c = c.child(rx::row().items_center()
            .gap_2()
            .child(rx::div().size_2().rounded_full().bg(rgb(0x22c55e)))
            .item(rx::div().text_sm().child(rx::label(service)), |it| it.flex_1())
            .child(Kbd::new(Text::data(&craft_ui::shortcut!("cmd-enter").symbols()))));
    }
    env::provide(env::Theme, Theme::dark().into(), move |_| c.into())
}
