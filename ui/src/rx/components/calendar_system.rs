use crate::intl::{self, Date, DatePart, DateStyle};
use alloc::string::String;
use icu_calendar::{AnyCalendar, AnyCalendarKind, Ref};
use icu_calendar::types::DateDuration;
use icu_datetime::preferences::CalendarAlgorithm;

/// The calendar used to lay out and navigate a [`super::Calendar`].
///
/// Dates passed between a calendar and its app remain ISO civil days.
/// Implement a custom system by returning the ISO days corresponding to
/// its month and year boundaries. Months and years must advance in date order.
/// The default formatting methods write ISO days for the current region.
pub trait CalendarSystem {
    /// The first day of the month containing `day`.
    fn first_of_month(&self, day: Date) -> Date;
    /// The first day of the year containing `day`.
    fn first_of_year(&self, day: Date) -> Date;
    /// The extended year number of `day`, increasing by one each year.
    fn year(&self, day: Date) -> i32;
    /// The number of months in the year containing `day`.
    fn months_in_year(&self, day: Date) -> u8;
    /// Move by months, keeping the day of the month or using the last day if it is shorter.
    fn add_months(&self, day: Date, months: i32) -> Date;
    /// Move by years, keeping the month and day where possible.
    fn add_years(&self, day: Date, years: i32) -> Date;
    /// A localized name for a month, year, or weekday.
    fn format_part(&self, day: Date, part: DatePart) -> String { intl::date_part(day, part) }
    /// A localized name for a day, used by assistive technology.
    fn format_date(&self, day: Date, style: DateStyle) -> String { intl::date(day, style) }
}

pub(super) struct Gregorian;

impl CalendarSystem for Gregorian {
    fn first_of_month(&self, day: Date) -> Date { day.first_of_month() }
    fn first_of_year(&self, day: Date) -> Date { day.add_months(1 - i32::from(day.month())).first_of_month() }
    fn year(&self, day: Date) -> i32 { day.year() }
    fn months_in_year(&self, _: Date) -> u8 { 12 }
    fn add_months(&self, day: Date, months: i32) -> Date { day.add_months(months) }
    fn add_years(&self, day: Date, years: i32) -> Date { day.add_months(years * 12) }
}

/// A standard calendar with arithmetic and localized names supplied by ICU.
pub struct IcuCalendarSystem {
    calendar: AnyCalendar,
    algorithm: CalendarAlgorithm,
}

impl IcuCalendarSystem {
    /// Use a specific Unicode calendar, such as `CalendarAlgorithm::Hebrew`.
    /// Returns `None` if the algorithm has no specific ICU calendar.
    pub fn new(algorithm: CalendarAlgorithm) -> Option<Self> {
        let calendar = AnyCalendar::new(AnyCalendarKind::try_from(algorithm).ok()?);
        Some(Self { calendar, algorithm })
    }

    fn day(&self, day: Date) -> icu_calendar::Date<Ref<'_, AnyCalendar>> {
        let iso = icu_calendar::Date::try_new_iso(day.year(), day.month(), day.day()).expect("ISO civil date");
        iso.to_calendar(Ref(&self.calendar))
    }

    fn shift(&self, day: Date, by: DateDuration) -> Date {
        let shifted = self.day(day).try_added_with_options(by, Default::default()).expect("calendar date in range");
        let iso = shifted.to_calendar(icu_calendar::Iso);
        Date::new(iso.year().extended_year(), iso.month().ordinal, iso.day_of_month().0).expect("ISO civil date")
    }
}

impl CalendarSystem for IcuCalendarSystem {
    fn first_of_month(&self, day: Date) -> Date { day.add_days(1 - i32::from(self.day(day).day_of_month().0)) }
    fn first_of_year(&self, day: Date) -> Date {
        self.add_months(self.first_of_month(day), 1 - i32::from(self.day(day).month().ordinal))
    }
    fn year(&self, day: Date) -> i32 { self.day(day).year().extended_year() }
    fn months_in_year(&self, day: Date) -> u8 { self.day(day).months_in_year() }
    fn add_months(&self, day: Date, months: i32) -> Date { self.shift(day, DateDuration::for_months(months)) }
    fn add_years(&self, day: Date, years: i32) -> Date { self.shift(day, DateDuration::for_years(years)) }
    fn format_part(&self, day: Date, part: DatePart) -> String { intl::date_part_with_calendar(&intl::region(), day, part, Some(self.algorithm)) }
    fn format_date(&self, day: Date, style: DateStyle) -> String { intl::date_with_calendar(&intl::region(), day, style, Some(self.algorithm)) }
}
