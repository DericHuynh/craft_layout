//! Shared calendar semantics, virtual viewport behavior and onboarding.
use craft_ui::{
    intl::{Date, DateStyle, Weekday, date},
    prelude::*,
    rx::components::*,
};
use std::{cell::Cell, rc::Rc};

fn day(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).unwrap()
}
fn label(s: &str) -> Text {
    Text::data(s)
}

#[test]
fn whole_periods_cross_year_boundaries_and_cover_leap_days() {
    let jan = day(2025, 1, 1);
    assert_eq!(
        Period::Week(Some(Weekday::Monday)).bounds(jan),
        (day(2024, 12, 30), day(2025, 1, 5))
    );
    assert_eq!(
        Period::Week(Some(Weekday::Sunday)).bounds(jan),
        (day(2024, 12, 29), day(2025, 1, 4))
    );
    let leap = day(2024, 2, 29);
    assert_eq!(Period::Month.bounds(leap), (day(2024, 2, 1), leap));
    assert_eq!(
        Period::Quarter.bounds(leap),
        (day(2024, 1, 1), day(2024, 3, 31))
    );
    assert_eq!(
        Period::Quarter.bounds(day(2024, 12, 22)),
        (day(2024, 10, 1), day(2024, 12, 31))
    );
    assert_eq!(
        Period::Year.bounds(leap),
        (day(2024, 1, 1), day(2024, 12, 31))
    );
    let mut value = Period::Quarter.empty();
    assert!(!value.ready_to_submit());
    value.pick(leap);
    assert!(value.ready_to_submit() && value.between(leap) && value.picked(day(2024, 3, 31)));
    value.clear();
    assert_eq!(value.anchor(), None);
}

#[test]
fn calendar_checks_the_entire_period_before_committing() {
    let seen = Rc::new(Cell::new(None));
    let selected = seen.clone();
    let mut app = Harness::rx(480., 460., move |cx| {
        let value = cx.input(Period::Week(Some(Weekday::Monday)).empty());
        let selected = selected.clone();
        Calendar::new(value)
            .month(day(2025, 1, 1))
            .label(label("Week"))
            .min_date(day(2025, 1, 1))
            .disabled_dates(|d| d == day(2025, 1, 8))
            .on_select(move |_, value| selected.set(value.bounds()))
            .into()
    });
    let button = |d| date(day(2025, 1, d), DateStyle::Full);
    for n in [3, 7] {
        app.click(Role::Button.labeled(&button(n)));
        assert_eq!(seen.get(), None);
    }
    app.focus(Role::Button.labeled(&button(14)))
        .press(Key::Enter);
    assert_eq!(seen.get(), Some((day(2025, 1, 13), day(2025, 1, 19))));
}

#[test]
fn tile_grid_queries_both_axes_and_honors_exclusive_edges() {
    let layout = TileGrid::new(1_000_000, 50, 100., 20.);
    let v = Bounds {
        x: 200.,
        y: 4000.,
        width: 200.,
        height: 40.,
    };
    assert_eq!(
        layout
            .visible(v)
            .iter()
            .map(|r| r.index)
            .collect::<Vec<_>>(),
        [10002, 10003, 10052, 10053]
    );
    assert!(layout.visible(Bounds { x: 5000., ..v }).is_empty());
    assert!(layout.visible(Bounds { height: 0., ..v }).is_empty());
}

#[test]
fn shortest_lane_indexes_match_an_exhaustive_intersection() {
    let layout = Waterfall::new(4, 100., (0..400).map(|i| 30. + (i * 31 % 79) as f32));
    let all = layout.visible(Bounds {
        x: 0.,
        y: 0.,
        width: 400.,
        height: layout.extent().1,
    });
    assert_eq!(all.len(), 400);
    for y in (0..8000).step_by(73) {
        let v = Bounds {
            x: 130.,
            y: y as f32,
            width: 140.,
            height: 143.,
        };
        let expected = all
            .iter()
            .filter(|r| {
                r.rect.x < 270.
                    && r.rect.x + 100. > 130.
                    && r.rect.y < v.y + 143.
                    && r.rect.y + r.rect.height > v.y
            })
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(layout.visible(v), expected);
    }
}

#[test]
fn scrolling_recycles_offscreen_cells_with_absolute_set_positions() {
    let mut app = Harness::rx(250., 120., |cx| {
        let at = cx.input((0., 0.));
        virtual_tiles(
            cx,
            label("Tiles"),
            TileGrid::new(1000, 1000, 100., 40.),
            at,
            |_, i| craft_ui::rx::label(Text::data(format!("#{i}"))).into(),
        )
        .size_full()
        .into()
    });
    let items = |app: &Harness| {
        app.accessibility()
            .into_iter()
            .filter(|n| n.role == Role::ListItem)
            .map(|n| (n.pos_in_set.unwrap(), n.size_of_set.unwrap()))
            .collect::<Vec<_>>()
    };
    let initial = items(&app);
    assert_eq!(initial.len(), 9);
    assert_eq!(initial[0], (1, 1_000_000));
    app.focus(Role::List.labeled("Tiles")).press(Key::End);
    assert_eq!(items(&app).last(), Some(&(1_000_000, 1_000_000)));
    app.press(Key::Home);
    assert_eq!(items(&app), initial);
}

#[test]
fn onboarding_skips_missing_content_and_restores_focus() {
    let mut app = Harness::rx(520., 500., |cx| {
        let open = cx.input(false);
        let target = cx.node_ref();
        let missing = cx.node_ref();
        let end = cx.node_ref();
        let first = cx.bounds_cell();
        let dialog = tour(
            cx,
            open,
            vec![
                TourStep::new(target, label("First")).bounds(first),
                TourStep::new(missing, label("Skipped")),
                TourStep::new(end, label("Last")),
            ],
            TourLabels {
                title: label("Guide"),
                previous: label("Back"),
                next: label("Next"),
                finish: label("Done"),
            },
        );
        div()
            .child(Button::new(label("Begin")).on_click(move |cx| cx[open] = true))
            .child(div().node_ref(target).bounds(first).child(label("Account")))
            .child(div().node_ref(end).child(label("Reports")))
            .child(dialog)
            .into()
    });
    let begin = Role::Button.labeled("Begin");
    app.click(begin).advance(400.);
    assert!(app.exists(Role::Dialog.labeled("Guide")));
    app.click(Role::Button.labeled("Next"));
    assert!(app.exists(Role::Button.labeled("Done")));
    app.click(Role::Button.labeled("Back"));
    assert!(app.exists(Role::Button.labeled("Next")));
    app.press(Key::Escape).advance(400.);
    assert!(app.is_focused(begin));
}

#[test]
fn route_links_and_panel_tabs_keep_their_own_semantics() {
    let mut app = Harness::rx(460., 220., |cx| {
        let current = cx.input(0);
        div()
            .child(bottom_links(
                label("Routes"),
                18.,
                [Link::new(label("Docs"))
                    .href(craft_ui::url::Url::from_static("https://example.com/"))],
            ))
            .child(bottom_tabs(
                label("Reports"),
                0.,
                TabBar::new(current)
                    .tab(0, label("Month"))
                    .tab(1, label("Year")),
            ))
            .into()
    });
    assert!(app.exists(Role::Link.labeled("Docs")));
    assert!(app.bounds(Role::Navigation.labeled("Routes")).height >= 70.);
    app.focus(Role::Tab.labeled("Month")).press(Key::Right);
    assert!(app.is_focused(Role::Tab.labeled("Year")));
}
