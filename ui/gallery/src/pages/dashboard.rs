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

/// What the Dashboard page says.
#[messages]
pub enum DashboardMsg {
    #[text("Dashboard")] Title,
    #[text("Tiles reflow with their container's width, values ease to new targets, and the chart redraws from a memo.")] Subtitle,
    #[text("Shuffle data")] Shuffle,
    #[text("Revenue")] Revenue,
    #[text("Active users")] ActiveUsers,
    #[text("Response time")] ResponseTime,
    #[text("Uptime")] Uptime,
    #[text("{0}k$")] Thousands(u32),
    #[text("{0}")] Count(u32),
    #[text("{0}ms")] Millis(u32),
    #[text("{0}%")] Percent(u32),
    #[text("Monthly volume")] MonthlyVolume,
    #[text("12 months")] TwelveMonths,
    #[text("Above target")] AboveTarget,
    #[text("Below target")] BelowTarget,
    #[text("Deploys")] Deploys,
    #[text("Healthy")] Healthy,
    #[text("This card keeps a dark theme of its own: a theme scope.")] OwnTheme,
    #[text("api")] Api,
    #[text("web")] Web,
    #[text("worker")] Worker,
    #[text("Signups")] Signups,
    #[text("Traffic sources")] Sources,
    #[text("This month")] ThisMonth,
    #[text("Search")] Search,
    #[text("Direct")] Direct,
    #[text("Social")] Social,
    #[text("Referral")] Referral,
    #[text("Share price")] Stock,
    #[text("This week")] ThisWeek,
    #[text("Service health")] Health,
    #[text("Signup funnel")] Funnel,
    #[text("Visits")] Visits,
    #[text("Trials")] Trials,
    #[text("Paid")] Paid,
    #[text("Left")] Left,
}

use DashboardMsg as M;
use crate::round;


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
        .style_with(move |cx, s| { let w = cx[size].width; s.grid_cols(if w > 860.0 { 4 } else if w > 300.0 { 2 } else { 1 }) });
    for (i, metric) in METRICS.iter().enumerate() {
        tiles = tiles.child(stat_tile(cx, metric, move |cx| 0.35 + 0.6 * noise(cx[seed], 100 + i as u32)));
    }
    rx::div()
        .gap_6()
        .child(
            // The button goes under the heading when they do not fit side
            // by side (a phone).
            rx::row().items_end()
                .justify_between()
                .flex_wrap()
                .gap_4()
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
                .child(card().child(card_title(M::MonthlyVolume, Tag::new(M::TwelveMonths).info())).child(chart(series)).grow(3.0).flex_basis(px(320.0)))
                .child(rx::div().child(dark_card()).flex_1().flex_basis(px(288.0))),
        )
        .child(trends(series))
        .child(more_charts())
        .into()
}

/// A tile whose number and bar ease to `share` of the metric's goal.
fn stat_tile<'b>(cx: &mut rx::Ui<'b>, metric: &'static Metric, share: impl Fn(&rx::Ctx<'b>) -> f32 + 'b) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card};
    let share = cx.derive(share);
    let eased = cx.animated(move |cx| cx[share], 500.0);
    let rising = move |cx: &rx::Ctx<'b>| cx[share] >= 0.6;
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

/// The series as bars, a month each; they redraw when it or the size
/// change, and the pointer reads a month.
fn chart<'b>(series: rx::Derived<'b, Vec<f32>>) -> rx::Element<'b> {
    use rx::components::Chart;
    rx::div().h_48().w_full().child(Chart::bar(move |cx| cx[series].iter().copied().enumerate().collect::<Vec<_>>(), |_, &(month, _): &(usize, f32)| month_name(month), |&(_, v)| round(v * 10.0) / 10.0)
        .color(|&(month, _)| if month % 3 == 2 { rgb(0xec4899).into() } else { rgb(0x6366f1).into() })
        .label(M::MonthlyVolume))
}

/// The name of month `index` (from 0) of a year, the region's way.
fn month_name(index: usize) -> Text {
    let day = craft_ui::intl::Date::new(2026, index as u8 + 1, 1).unwrap_or_else(|| unreachable!("a month of 2026"));
    Text::from(craft_ui::strings::KitMessage::Formatted(craft_ui::intl::date_part(day, craft_ui::intl::DatePart::Month { short: true })))
}

/// A week of prices, the service's health and the signup funnel.
fn more_charts<'b>() -> rx::Element<'b> {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Chart, Sankey, Tag};
    let days: [(u8, [f32; 4]); 5] = [(0, [120.0, 128.0, 118.0, 126.0]), (1, [126.0, 131.0, 121.0, 123.0]), (2, [123.0, 125.0, 112.0, 115.0]), (3, [115.0, 124.0, 113.0, 122.0]), (4, [122.0, 133.0, 121.0, 131.0])];
    // 2026-01-05 was a Monday.
    let weekday = |d: u8| Text::from(craft_ui::strings::KitMessage::Formatted(craft_ui::intl::date_part(craft_ui::intl::Date::new(2026, 1, 5 + d).unwrap_or_else(|| unreachable!("a January day")), craft_ui::intl::DatePart::Weekday)));
    let health = [(M::Revenue, 72.0f32), (M::ActiveUsers, 88.0), (M::ResponseTime, 64.0), (M::Uptime, 96.0)];
    let funnel = [(M::Visits, M::Trials, 420.0f32), (M::Visits, M::Left, 580.0), (M::Trials, M::Paid, 160.0), (M::Trials, M::Left, 260.0)];
    rx::row().gap_4().flex_wrap().items_start()
        .child(card().child(card_title(M::Stock, Tag::new(M::ThisWeek).info()))
            .child(rx::div().h_48().w_full().child(Chart::candlestick(move |_| days.to_vec(), move |_, &(d, _): &(u8, [f32; 4])| weekday(d), |&(_, ohlc)| ohlc).label(M::Stock))).flex_1().flex_basis(px(288.0)))
        .child(card().child(card_title(M::Health, Tag::new(M::ThisMonth).info()))
            .child(rx::div().h(px(240.0)).w_full().child(Chart::radar(move |_| health.to_vec(), |_, (m, _): &(M, f32)| m.clone(), |&(_, v)| v).label(M::Health))).flex_1().flex_basis(px(288.0)))
        .child(card().child(card_title(M::Funnel, Tag::new(M::ThisMonth).info()))
            .child(rx::div().h(px(240.0)).w_full().child(Sankey::new(move |_| funnel.to_vec(), |_, m: &M| m.clone()).label(M::Funnel))).grow(2.0).flex_basis(px(360.0)))
}

/// Signups over the year, and where visitors came from.
fn trends<'b>(series: rx::Derived<'b, Vec<f32>>) -> rx::Element<'b> {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Chart, Tag};
    let sources = [(M::Search, 46.0f32), (M::Direct, 28.0), (M::Social, 16.0), (M::Referral, 10.0)];
    rx::row().gap_4().flex_wrap().items_start()
        .child(card().child(card_title(M::Signups, Tag::new(M::TwelveMonths).info()))
            .child(rx::div().h_48().w_full().child(Chart::area(move |cx| cx[series].iter().copied().enumerate().collect::<Vec<_>>(), |_, &(month, _): &(usize, f32)| month_name(month), |&(_, v)| round((100.0 - v) * 4.0)).label(M::Signups))).grow(3.0).flex_basis(px(320.0)))
        .child(card().child(card_title(M::Sources, Tag::new(M::ThisMonth).info()))
            .child(rx::div().h(px(220.0)).w_full().child(Chart::pie(move |_| sources.to_vec(), |_, (source, _): &(M, f32)| source.clone(), |&(_, share)| share).inner_radius(0.6).label(M::Sources))).flex_1().flex_basis(px(288.0)))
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
            .child(rx::div().text_sm().child(rx::label(service)).flex_1())
            .child(Kbd::new(Text::data(&craft_ui::shortcut!("mod-enter").symbols()))));
    }
    env::provide(env::Theme, Theme::dark().into(), move |_| c)
}
