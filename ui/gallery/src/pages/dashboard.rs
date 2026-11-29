//! A responsive grid of animated stat tiles, a chart drawn on a canvas,
//! and a card that keeps a dark theme of its own.

use crate::ui::{caption, card, card_title, heading};
use alloc::format;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;

struct Metric {
    label: &'static str,
    icon: IconName,
    unit: &'static str,
    /// The tile's bar is the value as a share of this.
    goal: f32,
}

const METRICS: [Metric; 4] = [
    Metric { label: "Revenue", icon: IconName::CreditCard, unit: "k$", goal: 120.0 },
    Metric { label: "Active users", icon: IconName::User, unit: "", goal: 9000.0 },
    Metric { label: "Response time", icon: IconName::Clock, unit: "ms", goal: 400.0 },
    Metric { label: "Uptime", icon: IconName::TrendingUp, unit: "%", goal: 100.0 },
];

/// A deterministic shuffle: the same seed gives the same numbers.
fn noise(seed: u32, i: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) ^ i.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x % 10_000) as f32 / 10_000.0
}

pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    let seed = cx.signal(7u32);
    // One series of twelve months, derived from the seed.
    let series = cx.memo(move || (0..12).map(|month| 30.0 + 70.0 * noise(seed.get(), month)).collect::<Vec<f32>>());

    let tiles = METRICS.iter().enumerate().map(move |(i, metric)| stat_tile(cx, metric, move || 0.35 + 0.6 * noise(seed.get(), 100 + i as u32)));

    v_flex()
        .gap_6()
        .child(
            h_flex()
                .justify_between()
                .child(heading("Dashboard", "Tiles reflow with their container's width, values ease to new targets, and the chart redraws from a memo."))
                .child(Button::new("shuffle").label("Shuffle data").icon(IconName::Refresh).primary().on_click(move |_| seed.set_with(|seed| seed + 1))),
        )
        // A container query: as many columns as the grid's own width fits.
        .child(div().id("tiles").grid().gap_4().container_query(|bounds, s| s.grid_cols(if bounds.width > 860.0 { 4 } else if bounds.width > 440.0 { 2 } else { 1 })).children(tiles))
        .child(
            h_flex()
                .gap_4()
                .items_start()
                .child(card().flex_1().child(card_title("Monthly volume", Tag::info().child("12 months"))).child(chart(series)))
                .child(dark_card()),
        )
        .into_view()
}

/// A tile whose number and bar ease to `share()` of the metric's goal.
fn stat_tile<'a>(cx: Cx<'a>, metric: &'a Metric, share: impl Fn() -> f32 + 'a) -> View<'a> {
    let share = cx.memo(move || share());
    let eased = cx.animated(move || share.get(), 500.0);
    let rising = move || share.get() >= 0.6;
    card()
        .gap_2()
        .child(
            h_flex()
                .justify_between()
                .child(caption(metric.label))
                .child(Icon::new(metric.icon).size(px(16.0)).text_color(colors().muted_foreground)),
        )
        .child(div().text_2xl().font_bold().child(text(move || format!("{:.0}{}", eased.get() * metric.goal, metric.unit))))
        .child(div().h_2().w_full().rounded_full().bg(colors().muted).child(div().h_full().rounded_full().bg(linear_gradient(90.0, rgb(0x6366f1), rgb(0x22d3ee))).reactive(move |s| s.w(relative(eased.get())))))
        .child(
            h_flex()
                .gap_1()
                .reactive(move |s| s.text_color(if rising() { rgb(0x16a34a) } else { rgb(0xdc2626) }))
                .child(dynamic(move || Icon::new(if rising() { IconName::TrendingUp } else { IconName::TrendingDown }).size(px(14.0))))
                .child(text(move || if rising() { "Above target" } else { "Below target" }).text_xs()),
        )
        .into_view()
}

/// Bars drawn on a canvas; it repaints when the series or its size change.
fn chart<'a>(series: &'a Memo<Vec<f32>>) -> Div<'a> {
    canvas(move |c, bounds| {
        series.with(|values| {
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
    })
    .h_48()
    .w_full()
}

/// A subtree with its own theme: dark here whatever the window's is.
fn dark_card<'a>() -> View<'a> {
    theme_scope(Theme::dark, |_| {
        card()
            .w_72()
            .child(card_title("Deploys", Tag::success().child("Healthy")))
            .child(caption("This card keeps a dark theme of its own: a theme scope."))
            .children(["api", "web", "worker"].into_iter().map(|service| {
                h_flex()
                    .gap_2()
                    .child(div().size_2().rounded_full().bg(rgb(0x22c55e)))
                    .child(div().flex_1().text_sm().child(service))
                    .child(Kbd::new("cmd-enter"))
            }))
            .into_view()
    })
}
