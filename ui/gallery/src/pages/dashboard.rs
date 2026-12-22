//! A responsive grid of animated stat tiles, a chart drawn on a canvas,
//! and a card that keeps a dark theme of its own.

use craft_ui::components::*;
use craft_ui::intl::{Date, DatePart};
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
    #[text("${0}k")] Thousands(u32),
    #[text("{0}")] Count(u32),
    #[text("{0} ms")] Millis(u32),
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
#[view]
pub fn page(cx: &mut rx::Ui) {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Button, Tag};
    let seed = cx.input(7u32);
    // The two charts share their rows and labels. A data shuffle leaves
    // the labels alone, and a language change leaves the values alone.
    let series = cx.derive(move |cx| {
        let seed = cx[seed];
        core::array::from_fn::<_, 12, _>(|month| (month, 18.0 + 4.3 * month as f32 + 34.0 * noise(seed, month as u32)))
    });
    let months = date_labels(cx, DatePart::Month { short: true }, |i| Date::new(2026, i + 1, 1));
    // A container query is a rule over the grid's own size: as many
    // columns as its width fits.
    let size = cx.bounds_cell();
    let mut tiles = rx::grid().id(Ids::Tiles).gap_4().bounds(size)
        .style_with(move |cx, s| { let w = cx[size].width; s.grid_cols(if w >= 780.0 { 4 } else if w >= 296.0 { 2 } else { 1 }) });
    for (i, metric) in METRICS.iter().enumerate() {
        tiles = tiles.child(stat_tile(cx, metric, i, move |cx| 0.35 + 0.6 * noise(cx[seed], 100 + i as u32)));
    }
    rx::div().gap_4()
        .child(rx::div().gap_2().pb_2()
            .child(rx::row().items_center().justify_between().flex_wrap().gap_2()
                .child(rx::div().text_3xl().font_bold().tracking_tight().child(rx::label(M::Title)))
                .child(Button::new(M::Shuffle).id(Ids::Shuffle).icon(IconName::Refresh).primary().on_click(move |cx| cx[seed] += 1)))
            .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::label(M::Subtitle))))
        .child(tiles)
        // The chart beside the deploys card, or above it when the two do
        // not fit side by side (a phone): each then fills its line.
        .child(
            rx::row()
                .gap_4()
                .items_start()
                .flex_wrap()
                .child(card().child(card_title(M::MonthlyVolume, Tag::new(M::TwelveMonths).rounded_full())).child(chart(series, months)).grow(3.0).flex_basis(px(320.0)))
                .child(rx::div().child(dark_card()).flex_1().flex_basis(px(320.0))),
        )
        .child(trends(series, months))
        .child(more_charts(cx))
}

/// A tile whose number and bar ease to `share` of the metric's goal.
fn stat_tile<'b>(cx: &mut rx::Ui<'b>, metric: &'static Metric, index: usize, share: impl Fn(&rx::Ctx<'b>) -> f32 + 'b) -> rx::Element<'b> {
    use crate::ui::rx::{caption, card};
    let share = cx.derive(share);
    let eased = cx.animated(move |cx| cx[share], 500.0);
    let rising = move |cx: &rx::Ctx<'b>| cx[share] >= 0.6;
    let c = colors();
    let tone = [c.chart_2, c.chart_3, c.chart_4, c.chart_1][index];
    card().p_4().gap_2().min_w_0()
        .below(crate::app::NARROW, |s| s.p_3())
        .child(
            rx::row().items_center()
                .justify_between()
                .child(caption(rx::label(metric.label.clone())).font_medium().min_w_0())
                .child(rx::div().size_7().flex_shrink_0().items_center().justify_center().rounded_lg()
                    .bg(tone.opacity(0.12)).text_color(tone.mix(c.foreground, 0.2)).child(rx::icon(metric.icon).size_4())),
        )
        .child(rx::div().text_3xl().below(crate::app::NARROW, |s| s.text_2xl()).font_semibold().tracking_tight().tabular_nums().grow(1.0).justify_end().child(rx::text(move |cx| (metric.unit)((cx[eased] * metric.goal + 0.5) as u32))))
        .child(rx::div().h_1().w_full().rounded_full().bg(colors().secondary).child(rx::div().h_full().rounded_full().bg(tone).style_with(move |cx, s| s.w(relative(cx[eased])))))
        .child(
            rx::row().items_center()
                .gap_1()
                .style_with(move |cx, s| s.text_color(if rising(cx) { colors().success } else { colors().danger }))
                .child(rx::show(move |cx| rising(cx)).then_element(|_| rx::icon(IconName::TrendingUp).size(Axes::BOTH, px(14.0))))
                .child(rx::show(move |cx| !rising(cx)).then_element(|_| rx::icon(IconName::TrendingDown).size(Axes::BOTH, px(14.0))))
                .child(rx::div().text_xs().child(rx::text(move |cx| if rising(cx) { M::AboveTarget } else { M::BelowTarget }))),
        )
}

type MonthlySeries<'b> = rx::Derived<'b, [(usize, f32); 12]>;
type MonthLabels<'b> = rx::Derived<'b, [Text; 12]>;

/// The series as bars, a month each. The pointer reads a month.
fn chart<'b>(series: MonthlySeries<'b>, months: MonthLabels<'b>) -> rx::Element<'b> {
    use rx::components::Chart;
    rx::div().h_48().w_full().child(Chart::bar(move |cx| cx[series].to_vec(), move |cx, &(month, _): &(usize, f32)| cx[months][month].clone(), |&(_, v)| round(v * 10.0) / 10.0)
        .bar_radius(5.0)
        .color(|&(month, _)| if month == 11 { colors().chart_2 } else { colors().chart_2.mix(colors().background, 0.26) })
        .label(M::MonthlyVolume))
}

/// Format each date once per locale, outside the chart's paint and hover rules.
fn date_labels<'b, const N: usize>(
    cx: &mut rx::Ui<'b>,
    part: DatePart,
    date: impl Fn(u8) -> Option<Date> + 'b,
) -> rx::Derived<'b, [Text; N]> {
    cx.derive(move |cx| {
        let region = env::get(cx, env::Region);
        core::array::from_fn::<_, N, _>(|i| {
            let day = date(i as u8).expect("a valid chart date");
            let label = craft_ui::intl::date_part_in(&region, day, part);
            Text::from(craft_ui::strings::KitMessage::Formatted(label))
        })
    })
}

/// A week of prices, the service's health and the signup funnel.
fn more_charts<'b>(cx: &mut rx::Ui<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Chart, Sankey, Tag};
    let days: [(u8, [f32; 4]); 5] = [(0, [120.0, 128.0, 118.0, 126.0]), (1, [126.0, 131.0, 121.0, 123.0]), (2, [123.0, 125.0, 112.0, 115.0]), (3, [115.0, 124.0, 113.0, 122.0]), (4, [122.0, 133.0, 121.0, 131.0])];
    // 2026-01-05 was a Monday.
    let weekdays = date_labels::<5>(cx, DatePart::Weekday, |i| Date::new(2026, 1, 5 + i));
    let health = [(M::Revenue, 72.0f32), (M::ActiveUsers, 88.0), (M::ResponseTime, 64.0), (M::Uptime, 96.0)];
    let funnel = [(M::Visits, M::Trials, 420.0f32), (M::Visits, M::Left, 580.0), (M::Trials, M::Paid, 160.0), (M::Trials, M::Left, 260.0)];
    rx::row().gap_4().flex_wrap().items_start()
        .child(card().child(card_title(M::Stock, Tag::new(M::ThisWeek).rounded_full()))
            .child(rx::div().h(px(240.0)).w_full().child(Chart::candlestick(move |_| days.to_vec(), move |cx, &(d, _): &(u8, [f32; 4])| cx[weekdays][usize::from(d)].clone(), |&(_, ohlc)| ohlc).label(M::Stock))).flex_1().flex_basis(px(288.0)))
        .child(card().child(card_title(M::Health, Tag::new(M::ThisMonth).rounded_full()))
            .child(rx::div().h(px(240.0)).w_full().child(Chart::radar(move |_| health.to_vec(), |_, (m, _): &(M, f32)| m.clone(), |&(_, v)| v).label(M::Health))).flex_1().flex_basis(px(288.0)))
        .child(card().child(card_title(M::Funnel, Tag::new(M::ThisMonth).rounded_full()))
            .child(rx::div().h(px(240.0)).w_full().child(Sankey::new(move |_| funnel.to_vec(), |_, m: &M| m.clone()).label(M::Funnel))).grow(2.0).flex_basis(px(360.0)))
}

/// Different monthly conversion rates keep the two series correlated
/// without giving the area chart the same shape as the volume bars.
fn signup_rate(month: usize) -> f32 {
    [2.9, 3.2, 4.2, 3.4, 5.9, 2.3, 4.2, 3.5, 4.1, 2.7, 3.7, 4.4][month]
}

/// Signups over the year, and where visitors came from.
fn trends<'b>(series: MonthlySeries<'b>, months: MonthLabels<'b>) -> rx::Element<'b> {
    use crate::ui::rx::{card, card_title};
    use rx::components::{Chart, Tag};
    let sources = [(M::Search, 46.0f32), (M::Direct, 28.0), (M::Social, 16.0), (M::Referral, 10.0)];
    rx::row().gap_4().flex_wrap().items_start()
        .child(card().child(card_title(M::Signups, Tag::new(M::TwelveMonths).rounded_full()))
            .child(rx::div().h_48().w_full().child(Chart::area(move |cx| cx[series].to_vec(), move |cx, &(month, _): &(usize, f32)| cx[months][month].clone(), |&(month, v)| round(v * signup_rate(month))).color(|_| colors().chart_3).label(M::Signups))).grow(3.0).flex_basis(px(320.0)))
        .child(card().child(card_title(M::Sources, Tag::new(M::ThisMonth).rounded_full()))
            .child(rx::div().h_48().w_full().child(Chart::pie(move |_| sources.to_vec(), |_, (source, _): &(M, f32)| source.clone(), |&(_, share)| share).inner_radius(0.72).label(M::Sources))).flex_1().flex_basis(px(320.0)))
}

/// A subtree with its own theme: dark here whatever the window's is.
#[view]
fn dark_card() {
    use crate::ui::rx::{caption, card, card_title};
    use rx::components::Tag;
    let mut services = rx::column().gap_2();
    for (service, version) in [(M::Api, "2.8.4"), (M::Web, "4.1.0"), (M::Worker, "1.9.2")] {
        services = services.child(rx::row().items_center().gap_3().h_9()
            .child(rx::icon(IconName::CircleCheck).size_4().text_color(colors().success))
            .child(rx::div().text_sm().font_medium().flex_1().child(rx::label(service)))
            .child(caption(rx::label(Text::data(version))).font_mono()));
    }
    let panel = card()
        .child(card_title(M::Deploys, Tag::new(M::Healthy).rounded_full()
            .bg(colors().success.opacity(0.11)).text_color(colors().success)))
        .child(rx::column().min_h(px(192.0)).justify_between().gap_2()
            .child(services)
            .child(caption(rx::label(M::OwnTheme)).border_t_1().pt_3().border_color(Sides::ALL, colors().border)));
    env::provide(env::Theme, crate::themes::dark_theme().into(), move |_| panel)
}
