//! Civil dates and IANA time zones. Transition and offset resolution are
//! delegated to Jiff, with the same database available to WebAssembly.

use super::Date;
use core::fmt;

/// A time zone from the IANA database, such as `Europe/Berlin`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeZone(jiff::tz::TimeZone);

impl TimeZone {
    /// Look up an IANA zone name. An unrecognized name has no zone.
    pub fn parse(name: &str) -> Option<Self> { jiff::tz::TimeZone::get(name).ok().map(Self) }

    /// Coordinated Universal Time.
    pub fn utc() -> Self { Self(jiff::tz::TimeZone::UTC) }

    /// The zone's IANA name, when it has one.
    pub fn name(&self) -> Option<&str> { self.0.iana_name() }
}

/// A local date and time in a time zone, with a resolved instant.
#[derive(Clone, Debug)]
pub struct ZonedDateTime(jiff::Zoned);

impl PartialEq for ZonedDateTime {
    fn eq(&self, other: &Self) -> bool {
        self.0.timestamp() == other.0.timestamp() && self.0.time_zone() == other.0.time_zone()
    }
}

impl Eq for ZonedDateTime {}

impl fmt::Display for ZonedDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fmt::Display::fmt(&self.0, f) }
}

impl ZonedDateTime {
    /// Resolve a civil time. At a fall overlap the earlier instant is used.
    /// At a spring gap the time advances by the length of the gap.
    pub fn at(date: Date, hour: u8, minute: u8, second: u8, zone: &TimeZone) -> Option<Self> {
        let civil = jiff::civil::DateTime::new(
            i16::try_from(date.year()).ok()?, date.month() as i8, date.day() as i8,
            i8::try_from(hour).ok()?, i8::try_from(minute).ok()?, i8::try_from(second).ok()?, 0,
        ).ok()?;
        zone.0.to_zoned(civil).ok().map(Self)
    }

    /// The instant at the given Unix second, expressed in `zone`.
    pub fn from_unix_seconds(seconds: i64, zone: &TimeZone) -> Option<Self> {
        Some(Self(jiff::Timestamp::from_second(seconds).ok()?.to_zoned(zone.0.clone())))
    }

    pub(crate) fn from_unix_milliseconds(millis: i64, zone: &TimeZone) -> Option<Self> {
        Some(Self(jiff::Timestamp::from_millisecond(millis).ok()?.to_zoned(zone.0.clone())))
    }

    /// Read the clock in the system's local time zone.
    #[cfg(all(feature = "std", not(target_arch = "wasm32")))]
    pub fn system_now() -> Self { Self(jiff::Zoned::now()) }

    /// The local date in this value's zone.
    pub fn date(&self) -> Date {
        Date::new(i32::from(self.0.year()), self.0.month() as u8, self.0.day() as u8)
            .expect("Jiff's civil date is a valid ISO date")
    }

    /// The hour, minute, and second on the local clock.
    pub fn time(&self) -> (u8, u8, u8) { (self.0.hour() as u8, self.0.minute() as u8, self.0.second() as u8) }

    /// The current UTC offset in seconds.
    pub fn offset_seconds(&self) -> i32 { self.0.offset().seconds() }

    /// The value's time zone.
    pub fn time_zone(&self) -> TimeZone { TimeZone(self.0.time_zone().clone()) }

    /// Express this instant in another time zone.
    pub fn with_time_zone(&self, zone: &TimeZone) -> Self { Self(self.0.with_time_zone(zone.0.clone())) }

    /// Change the local date and resolve its offset, keeping the wall time
    /// across offset changes when that time exists on the new date.
    pub fn with_date(&self, date: Date) -> Option<Self> {
        let date = jiff::civil::Date::new(i16::try_from(date.year()).ok()?, date.month() as i8, date.day() as i8).ok()?;
        self.0.with().date(date).build().ok().map(Self)
    }
}
