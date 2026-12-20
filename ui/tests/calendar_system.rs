//! Calendar arithmetic and accessible navigation through an ICU leap month.

use craft_ui::intl::{CalendarAlgorithm, Date, DatePart, DateStyle};
use craft_ui::prelude::*;
use craft_ui::rx::components::{Calendar, CalendarSystem, CalendarView, IcuCalendarSystem};
use std::cell::Cell;
use std::rc::Rc;

fn date(year: i32, month: u8, day: u8) -> Date { Date::new(year, month, day).unwrap() }

fn hebrew() -> IcuCalendarSystem { IcuCalendarSystem::new(CalendarAlgorithm::Hebrew).unwrap() }

#[test]
fn hebrew_navigation_keeps_the_leap_month_and_selects_an_iso_day() {
    let system = hebrew();
    let adar_i = date(2024, 2, 10);
    let adar_ii = date(2024, 3, 11);
    let nisan = date(2024, 4, 9);
    assert_eq!(system.first_of_year(adar_ii), date(2023, 9, 16));
    assert_eq!(system.first_of_month(adar_ii.add_days(1)), adar_ii);
    assert_eq!(system.months_in_year(adar_ii), 13);
    assert_eq!(system.add_months(adar_i, 1), adar_ii);
    assert_eq!(system.add_months(adar_ii, 1), nisan);

    let picked = Rc::new(Cell::new(None));
    let result = picked.clone();
    let mut app = Harness::rx(360.0, 420.0, move |cx| {
        Calendar::new(cx.input(None::<Date>)).calendar_system(hebrew()).today(adar_ii.add_days(-1))
            .month(adar_i).on_select(move |_, day| result.set(*day)).into()
    });
    let caption = |day| system.format_part(day, DatePart::MonthYear);
    let label = |day| system.format_date(day, DateStyle::Full);
    assert!(caption(adar_i).contains("Adar I"));
    assert!(caption(adar_ii).contains("Adar II"));
    assert!(caption(nisan).contains("Nisan"));
    let has_grid = |app: &Harness, name| app.accessibility().iter().any(|node| node.role == Role::Grid && node.name == name);
    assert!(has_grid(&app, caption(adar_i)));
    app.focus(Role::Button.labeled(&label(adar_i))).press(Key::PageDown);
    assert!(has_grid(&app, caption(adar_ii)));
    assert!(app.accessibility().iter().any(|node| node.focused && node.name == label(adar_ii)));
    app.press(Key::PageDown).press(Key::Enter);
    assert!(has_grid(&app, caption(nisan)));
    assert_eq!(picked.get(), Some(nisan));
}

#[test]
fn the_month_picker_rebuilds_for_leap_and_common_years() {
    let system = hebrew();
    let first = date(2023, 9, 16);
    let mut app = Harness::rx(360.0, 420.0, move |cx| {
        Calendar::new(cx.input(None::<Date>)).calendar_system(hebrew()).today(first)
            .view(cx.input(CalendarView::Month)).into()
    });
    let months = |app: &Harness, first| {
        let year = system.format_part(first, DatePart::Year);
        app.accessibility().into_iter().filter(|node| node.role == Role::Button)
            .filter(|node| node.name != "Previous" && node.name != "Next" && node.name != year)
            .map(|node| node.name).collect::<Vec<_>>()
    };
    let expected = |first, count| (0..count).map(|offset| {
        system.format_part(system.add_months(first, offset), DatePart::Month { short: true })
    }).collect::<Vec<_>>();
    assert_eq!(months(&app, first), expected(first, 13));
    let current = |app: &Harness| app.accessibility().into_iter()
        .filter(|node| node.role == Role::Button && node.current)
        .map(|node| node.name).collect::<Vec<_>>();
    assert_eq!(current(&app), expected(first, 1));
    let json = craft_ui::a11y::Retained::new().update(app.accessibility()).to_json();
    assert_eq!(json.matches(r#""current":true,"currentKind":"true""#).count(), 1);
    app.click(Role::Button.labeled("Previous"));
    let common = date(2022, 9, 26);
    assert_eq!(months(&app, common), expected(common, 12));
    assert_eq!(current(&app), expected(common, 1));
    app.click(Role::Button.labeled("Next"));
    assert_eq!(months(&app, first), expected(first, 13));
    assert_eq!(current(&app), expected(first, 1));
}
