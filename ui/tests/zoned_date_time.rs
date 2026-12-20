use craft_ui::intl::{Date, TimeZone, ZonedDateTime};

#[test]
fn a_zoned_date_uses_the_transition_offset_and_keeps_wall_time_when_edited() {
    let zone = TimeZone::parse("Europe/Lisbon").unwrap();
    for ((month, day, minute), (next_month, next_day)) in [
        ((10, 14, 44), (11, 14)),
        ((10, 24, 33), (10, 25)),
    ] {
        let previous = ZonedDateTime::at(Date::new(2026, month, day).unwrap(), 9, minute, 0, &zone).unwrap();
        let next_date = Date::new(2026, next_month, next_day).unwrap();
        let edited = previous.with_date(next_date).unwrap();
        assert_eq!(previous.offset_seconds(), 3600);
        assert_eq!(edited.offset_seconds(), 0);
        assert_eq!(edited.date(), next_date);
        assert_eq!(edited.time(), (9, minute, 0));
        assert_eq!(edited.time_zone(), zone);
    }
}

#[test]
fn the_browser_wall_clock_reports_the_local_date_in_its_iana_zone() {
    let instant = 1_796_945_400_000f64; // 2026-12-10T23:30:00Z.
    craft_ui::web::host::wall_time(instant);
    craft_ui::web::host::time_zone("Europe/Berlin");
    assert_eq!(craft_ui::platform::today(), Date::new(2026, 12, 11));
    craft_ui::web::host::time_zone("America/New_York");
    assert_eq!(craft_ui::platform::today(), Date::new(2026, 12, 10));
    let now = craft_ui::platform::now().unwrap();
    assert_eq!(now.time(), (18, 30, 0));
    assert_eq!(now.time_zone().name(), Some("America/New_York"));
}

#[test]
fn a_date_field_edits_the_civil_part_of_its_zoned_binding() {
    use craft_ui::prelude::*;
    use craft_ui::rx;
    use craft_ui::rx::components::DateField;

    for (segment, from, to, minute) in [
        ("Month", Date::new(2026, 10, 14).unwrap(), Date::new(2026, 11, 14).unwrap(), 44),
        ("Day", Date::new(2026, 10, 24).unwrap(), Date::new(2026, 10, 25).unwrap(), 33),
    ] {
        let zone = TimeZone::parse("Europe/Lisbon").unwrap();
        let start = ZonedDateTime::at(from, 9, minute, 0, &zone).unwrap();
        let mut app = Harness::rx(500.0, 250.0, move |cx| {
            let value = cx.input(Some(start.clone()));
            rx::column()
                .child(DateField::zoned(value, start).label(Text::untranslated("Departure")))
                .child(rx::text(move |cx| Text::data(cx[value].as_ref().map_or_else(String::new, |date| date.to_string()))))
                .into()
        });
        app.click(Role::SpinButton.labeled(segment)).press(Key::Up);
        let expected = ZonedDateTime::at(to, 9, minute, 0, &zone).unwrap().to_string();
        assert!(app.texts().iter().any(|text| *text == expected), "{}", app.aria_snapshot());
    }
}
