use crate::ui::rx::{caption, card, card_title, heading};
use alloc::vec;
use craft_ui::{
    components::IconName,
    prelude::*,
    rx,
    rx::components::{
        Button, DatePicker, DateValue, Link, Period, TabBar, TourLabels, TourStep, bottom_links,
        bottom_tabs, tour,
    },
};

#[messages]
pub enum PatternsMsg {
    #[text("Periods and navigation")]
    Title,
    #[text("Pick a day to select its entire reporting period.")]
    Intro,
    #[text("Week")]
    Week,
    #[text("Month")]
    Month,
    #[text("Quarter")]
    Quarter,
    #[text("Year")]
    Year,
    #[text("Reporting period")]
    Range,
    #[text("Choose a date")]
    Pick,
    #[text("Start tour")]
    Start,
    #[text("Quick tour")]
    Tour,
    #[text("Use the calendar to select a whole period.")]
    CalendarStep,
    #[text("Use the tabs below to change the period. Arrow keys work too.")]
    NavStep,
    #[text("Back")]
    Back,
    #[text("Next")]
    Next,
    #[text("Finish")]
    Done,
    #[text("Resources")]
    Resources,
    #[text("Dates")]
    Dates,
    #[text("Accessibility")]
    Access,
}
use PatternsMsg as M;

#[view]
pub fn page(cx: &mut rx::Ui) {
    let selection = cx.input(Period::Quarter.empty());
    let unit = cx.input(Period::Quarter);
    let open = cx.input(false);
    let dates = cx.node_ref();
    let nav = cx.node_ref();
    let date_bounds = cx.bounds_cell();
    let nav_bounds = cx.bounds_cell();
    let tabs = TabBar::new(unit)
        .segmented()
        .tab(Period::Week(None), M::Week)
        .tab(Period::Month, M::Month)
        .tab(Period::Quarter, M::Quarter)
        .tab(Period::Year, M::Year)
        .on_change(move |cx, p| {
            cx[selection] = cx[selection]
                .anchor()
                .map_or_else(|| p.empty(), |d| p.containing(d));
        });
    let guide = tour(
        cx,
        open,
        vec![
            TourStep::new(dates, M::CalendarStep).bounds(date_bounds),
            TourStep::new(nav, M::NavStep).bounds(nav_bounds),
        ],
        TourLabels {
            title: M::Tour.into(),
            previous: M::Back.into(),
            next: M::Next.into(),
            finish: M::Done.into(),
        },
    );
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Intro))
        .child(
            card()
                .child(card_title(
                    M::Range,
                    Button::new(M::Start).icon(IconName::Play).primary().on_click(move |cx| cx[open] = true),
                ).flex_wrap())
                .child(
                    rx::div()
                        .node_ref(dates)
                        .bounds(date_bounds)
                        .gap_2()
                        .child(
                            DatePicker::new(selection)
                                .label(M::Range)
                                .placeholder(M::Pick),
                        )
                        .child(caption(rx::div().live().child(rx::text(move |cx| {
                            cx[selection].written().map(Text::data).unwrap_or_default()
                        })))),
                )
                .child(
                    bottom_tabs(M::Range, 0.0, tabs)
                        .node_ref(nav)
                        .bounds(nav_bounds),
                ),
        )
        .child(
            card().child(card_title(M::Resources, rx::div())).child(bottom_links(
                M::Resources,
                0.0,
                [
                    Link::new(M::Dates).href(craft_ui::url::Url::from_static(
                        "https://icu4x.unicode.org/",
                    )),
                    Link::new(M::Access)
                        .href(craft_ui::url::Url::from_static("https://www.w3.org/WAI/")),
                ],
            )),
        )
        .child(guide)
}
