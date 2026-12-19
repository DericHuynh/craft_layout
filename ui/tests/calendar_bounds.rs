//! Calendar navigation and selection within day-granular limits.

use craft_ui::intl::Date;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Calendar, CalendarView};

fn day(year: i32, month: u8, date: u8) -> Date { Date::new(year, month, date).unwrap() }

#[test]
fn year_options_respect_either_date_limit_or_a_cross_year_range() {
    for (minimum, maximum, initially_shown, expected) in [
        (None, Some(day(2026, 6, 30)), day(2026, 6, 30), (2007, 2026)),
        (Some(day(2020, 6, 30)), None, day(2020, 6, 30), (2020, 2039)),
        (Some(day(2020, 6, 30)), Some(day(2026, 6, 30)), day(2026, 6, 30), (2020, 2026)),
        (Some(day(2024, 8, 3)), Some(day(2025, 2, 3)), day(2025, 2, 1), (2024, 2025)),
    ] {
        let app = Harness::rx(360.0, 410.0, move |cx| {
            let mut calendar = Calendar::new(cx.input(None::<Date>)).today(initially_shown)
                .view(cx.input(CalendarView::Year));
            if let Some(first) = minimum { calendar = calendar.min_date(first); }
            if let Some(last) = maximum { calendar = calendar.max_date(last); }
            calendar.into()
        });
        let years = app.accessibility().iter()
            .filter(|node| node.role == Role::Button)
            .filter_map(|node| node.name.parse::<i32>().ok()).collect::<Vec<_>>();
        assert_eq!(years, (expected.0..=expected.1).collect::<Vec<_>>(), "{minimum:?} to {maximum:?}");
    }
}

#[test]
fn partial_month_bounds_clip_cursor_navigation_and_ignore_disabled_picks() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let on_pick = seen.clone();
    let mut app = Harness::rx(360.0, 410.0, move |cx| {
        Calendar::new(cx.input(None::<Date>)).today(day(2024, 8, 1))
            .min_date(day(2024, 8, 3)).max_date(day(2025, 2, 3))
            .on_select(move |_, picked| on_pick.borrow_mut().push(picked.unwrap())).into()
    });
    let read = |app: &Harness, button| app.accessibility().into_iter()
        .find(|n| n.role == Role::Button && n.name == button).unwrap();
    assert!(read(&app, "Previous").disabled);
    assert!(read(&app, "Friday, August 2, 2024").disabled);
    app.click(Role::Button.labeled("Friday, August 2, 2024"));
    assert!(seen.borrow().is_empty());
    app.focus(Role::Button.labeled("Saturday, August 3, 2024")).press(Key::Left);
    assert!(read(&app, "Saturday, August 3, 2024").focused);
    app.press(Key::Enter);
    assert_eq!(&*seen.borrow(), &[day(2024, 8, 3)]);
    for _ in 0..6 { app.click(Role::Button.labeled("Next")); }
    assert!(read(&app, "Next").disabled);
    assert!(read(&app, "Tuesday, February 4, 2025").disabled);
    app.focus(Role::Button.labeled("Monday, February 3, 2025")).press(Key::Right);
    assert!(read(&app, "Monday, February 3, 2025").focused);
    app.press(Key::Enter);
    assert_eq!(&*seen.borrow(), &[day(2024, 8, 3), day(2025, 2, 3)]);
}
