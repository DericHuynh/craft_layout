//! Single-action, whole-period selection for Calendar and DatePicker.
use super::{DateRange, DateValue};
use crate::intl::{self, Date, DatePart, Weekday};
use alloc::string::String;

/// A Gregorian reporting period. Weeks use the region at selection time unless
/// given a fixed start. An existing selection is stable across locale changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Period {
    /// A seven-day week with an optional first weekday override.
    Week(Option<Weekday>),
    /// One calendar month.
    Month,
    /// One of the four quarters starting in January, April, July or October.
    Quarter,
    /// January through December.
    Year,
}

impl Period {
    /// Inclusive date bounds of the period containing this day.
    pub fn bounds(self, day: Date) -> (Date, Date) {
        let month = day.first_of_month();
        let offset = i32::from(day.month() - 1);
        let (first, months) = match self {
            Self::Week(first) => {
                let start = super::calendar::start_of_week(
                    day,
                    first.map_or_else(intl::first_weekday, |d| d as u8),
                );
                return (start, start.add_days(6));
            }
            Self::Month => (month, 1),
            Self::Quarter => (month.add_months(-(offset % 3)), 3),
            Self::Year => (month.add_months(-offset), 12),
        };
        (first, first.add_months(months).add_days(-1))
    }

    /// Start without a selection, retaining the unit for the next pick.
    pub fn empty(self) -> PeriodSelection {
        PeriodSelection {
            period: self,
            bounds: None,
        }
    }

    /// Select the period containing this day.
    pub fn containing(self, day: Date) -> PeriodSelection {
        PeriodSelection {
            period: self,
            bounds: Some(self.bounds(day)),
        }
    }
}

/// Bind to `DatePicker::new` or `Calendar::new` like a day or date range.
/// Picking any day commits the entire period with one click or Enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PeriodSelection {
    period: Period,
    bounds: Option<(Date, Date)>,
}

impl PeriodSelection {
    /// The unit used to interpret a pick.
    pub fn period(self) -> Period {
        self.period
    }
    /// First and last days, both inclusive, if selected.
    pub fn bounds(self) -> Option<(Date, Date)> {
        self.bounds
    }
    /// Forget the selected dates but keep the unit.
    pub fn clear(&mut self) {
        self.bounds = None;
    }
}

impl DateValue for PeriodSelection {
    const MULTIPLE: bool = true;
    fn pick(&mut self, day: Date) {
        *self = self.period.containing(day);
    }
    fn selection_span(&self, day: Date) -> (Date, Date) {
        self.period.bounds(day)
    }
    fn picked(&self, day: Date) -> bool {
        self.bounds
            .is_some_and(|(first, last)| first == day || last == day)
    }
    fn between(&self, day: Date) -> bool {
        self.bounds
            .is_some_and(|(first, last)| first < day && day < last)
    }
    fn complete(&self) -> bool {
        self.bounds.is_some()
    }
    fn anchor(&self) -> Option<Date> {
        Some(self.bounds?.0)
    }
    fn written(&self) -> Option<String> {
        let (start, end) = self.bounds?;
        match self.period {
            Period::Month => Some(intl::date_part(start, DatePart::MonthYear)),
            Period::Year => Some(intl::date_part(start, DatePart::Year)),
            _ => Some(DateRange {
                start,
                end: Some(end),
            })
            .written(),
        }
    }
}
