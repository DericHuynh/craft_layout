//! Calendar today, keyboard focus, and selection at a fixed wall-clock instant.

use craft_ui::intl::{Date, TimeZone, ZonedDateTime};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::{Button, Calendar};
use std::cell::RefCell;
use std::rc::Rc;

const INSTANT: i64 = 1_796_945_400;
const DECEMBER_11_TODAY: &str = "Today, Friday, December 11, 2026";
const DECEMBER_10_TODAY: &str = "Today, Thursday, December 10, 2026";

fn tz(name: &str) -> TimeZone { TimeZone::parse(name).unwrap() }
fn december(day: u8) -> Date { Date::new(2026, 12, day).unwrap() }
fn now(zone: &str) -> ZonedDateTime { ZonedDateTime::from_unix_seconds(INSTANT, &tz(zone)).unwrap() }

fn assert_today(app: &Harness, name: &str) {
    let today: Vec<_> = app.accessibility().into_iter()
        .filter(|node| node.role == Role::Button && node.current)
        .map(|node| (node.name, node.current_kind)).collect();
    assert_eq!(today, vec![(name.into(), craft_ui::a11y::CurrentKind::Date)]);
}

struct FixedWallClock;

impl craft_ui::platform::Platform for FixedWallClock {
    fn open_url(&self, _: &craft_ui::url::Url<'_>) {}
    fn now(&self) -> Option<ZonedDateTime> { Some(now("Asia/Tokyo")) }
}

#[test]
fn an_empty_calendar_defaults_to_the_hosts_clock_and_focuses_that_day() {
    craft_ui::env::set(craft_ui::env::Platform, Some(Rc::new(FixedWallClock)));
    let selected = Rc::new(RefCell::new(None));
    let seen = selected.clone();
    let mut app = Harness::rx(390.0, 650.0, move |cx| {
        Calendar::new(cx.input(None::<ZonedDateTime>))
            .on_select(move |_, value| *seen.borrow_mut() = value.clone()).into()
    });
    assert_today(&app, DECEMBER_11_TODAY);
    app.focus(Role::Button.labeled("Next")).press(Key::Tab);
    assert!(app.accessibility().iter().any(|node| node.focused && node.name == DECEMBER_11_TODAY));
    app.press(Key::Enter);
    let selected = selected.borrow();
    let selected = selected.as_ref().expect("an initial zoned value was picked");
    let local = tz("Asia/Tokyo");
    assert_eq!(selected, &ZonedDateTime::at(december(11), 0, 0, 0, &local).unwrap());
    assert_eq!(selected.time_zone(), local);
    craft_ui::env::set(craft_ui::env::Platform, None);
}

#[test]
fn switching_the_zone_updates_the_today_marker_without_resetting_the_cursor() {
    let mut app = Harness::rx(390.0, 650.0, |cx| {
        let value = cx.input(None::<Date>);
        let zone = cx.input(Some(tz("Europe/Berlin")));
        rx::column().child(Button::new(Text::untranslated("Use New York")).on_click(move |cx| cx[zone] = Some(tz("America/New_York"))))
            .child(Calendar::new(value).now_with(|_| now("Asia/Tokyo"))
                .time_zone_with(move |cx| cx[zone].clone())).into()
    });
    let today_ring = |app: &Harness, name| app.computed_style(Role::Button.labeled(name)).border;
    assert_today(&app, DECEMBER_11_TODAY);
    assert_eq!(today_ring(&app, DECEMBER_11_TODAY), [1.0; 4]);
    assert_eq!(today_ring(&app, "Thursday, December 10, 2026"), [0.0; 4]);
    app.focus(Role::Button.labeled("Next")).press(Key::Tab).press(Key::Right);
    app.click(Role::Button.labeled("Use New York"));
    assert_today(&app, DECEMBER_10_TODAY);
    assert_eq!(today_ring(&app, DECEMBER_10_TODAY), [1.0; 4]);
    assert_eq!(today_ring(&app, "Friday, December 11, 2026"), [0.0; 4]);
    app.focus(Role::Button.labeled("Next")).press(Key::Tab);
    assert!(app.accessibility().iter().any(|node| node.focused && node.name == "Saturday, December 12, 2026"));
}

#[test]
fn picking_a_date_preserves_a_zoned_appointment_or_starts_an_empty_one_at_midnight() {
    let berlin = tz("Europe/Berlin");
    let new_york = tz("America/New_York");
    let stored = ZonedDateTime::at(december(25), 9, 0, 0, &new_york).unwrap();
    for (initial, expected) in [
        (None, ZonedDateTime::at(december(26), 0, 0, 0, &berlin).unwrap()),
        (Some(stored), ZonedDateTime::at(december(26), 9, 0, 0, &new_york).unwrap()),
    ] {
        let result = Rc::new(RefCell::new(None));
        let picked = result.clone();
        let display = berlin.clone();
        let mut app = Harness::rx(390.0, 650.0, move |cx| {
            Calendar::new(cx.input(initial)).time_zone(display).now_with(|_| now("Asia/Tokyo"))
                .on_select(move |_, value| *picked.borrow_mut() = value.clone()).into()
        });
        assert_today(&app, DECEMBER_11_TODAY);
        app.click(Role::Button.labeled("Saturday, December 26, 2026"));
        let picked = result.borrow();
        let picked = picked.as_ref().expect("a zoned date was picked");
        assert_eq!(picked, &expected);
        assert_eq!(picked.time_zone(), expected.time_zone());
    }
}
