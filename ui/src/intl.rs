//! Localization (`docs/history/STYLING.md` §5, phase K): languages, plural categories,
//! a formatting region for numbers, dates and lists, the chain of
//! strings a user's requested languages make, and which way a text reads
//! by its first strong character ([`direction`], [`line_direction`],
//! [`direction_at`]).
//!
//! Two things are kept apart, as ECMA-402 and Fluent keep them:
//!
//! - **The messages' language** is whatever [`Strings`] are provided for a
//!   message type ([`crate::strings`]). A [`Catalog`] holds the strings an
//!   app has, by [`Language`], and [`Catalog::negotiate`] chains them for
//!   the languages a user asks for: `de-CH`, then `de`, then English, each
//!   answering the messages it has.
//! - **The formatting region** is a part of its own, inherited like the
//!   others ([`env::provide`](crate::env::provide), [`env::set`](crate::env::set) for
//!   the host's): the numbers, dates and lists inside a message are written
//!   its way. An English interface used in Germany shows English words and
//!   German dates.
//!
//! A translation matches on a [`PluralCategory`], which is CLDR's and
//! closed, so a language's categories are checked like any other match:
//!
//! ```
//! use craft_ui::intl::{PluralCategory, plural};
//! use craft_ui::language;
//!
//! fn files(n: u32) -> String {
//!     match plural(&language!("pl"), n) {
//!         PluralCategory::One => format!("{n} plik"),
//!         PluralCategory::Few => format!("{n} pliki"),
//!         PluralCategory::Zero | PluralCategory::Two | PluralCategory::Many | PluralCategory::Other => format!("{n} plików"),
//!     }
//! }
//! assert_eq!([files(1), files(3), files(5), files(22)], ["1 plik", "3 pliki", "5 plików", "22 pliki"]);
//! ```
//!
//! The rules and the formats are CLDR's, through ICU4X with its compiled
//! data. Each function links only the data it reads, so an app that never
//! formats a date carries none of the calendars.
//!
//! That data covers every locale. An app that ships a few can build with
//! data for those alone: `icu4x-datagen` makes it, and `ICU4X_DATA_DIR`
//! (set in the app's `.cargo/config.toml`) has every ICU4X data crate read
//! it, as the gallery does (`gallery/icu_data.sh`). A region outside them
//! falls back to the root locale's formats.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::name::Message;
use crate::style::Dir;

use crate::strings::{MessageArg, SharedStrings, Strings};
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use fixed_decimal::{Decimal, FloatPrecision};
use icu_locale_core::Locale;

/// A language, or a regional or script variant of one: a BCP 47 language
/// tag, checked (`pl`, `de-CH`, `zh-Hant-TW`). Written as a literal with
/// [`language!`](crate::language), which refuses a bad tag at compile time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Language(Locale);

/// A tag that is not a BCP 47 language tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LanguageError;

impl Language {
    /// `tag` as a language, when it is one (`"de-CH"`, case and `_` forgiven).
    pub fn parse(tag: &str) -> Result<Self, LanguageError> {
        let tag = tag.trim().replace('_', "-");
        Locale::try_from_str(&tag).map(Language).map_err(|_| LanguageError)
    }

    #[doc(hidden)]
    pub const fn from_locale(locale: Locale) -> Self {
        Language(locale)
    }

    /// English (`en`): what messages are written in.
    pub fn english() -> Self {
        Language(icu_locale_core::locale!("en"))
    }

    /// Its tag, in canonical form (`de-CH`).
    pub fn tag(&self) -> String {
        self.0.to_string()
    }

    /// This language and the less specific ones it stands for, most
    /// specific first, as RFC 4647's lookup drops them: its extensions,
    /// its variants, its region, then its script. `zh-Hant-TW` gives
    /// `zh-Hant-TW`, `zh-Hant`, `zh`.
    pub fn chain(&self) -> Vec<Language> {
        let mut out = alloc::vec![self.clone()];
        let mut push = |locale: &Locale| {
            if out.last().is_some_and(|last| last.0 != *locale) {
                out.push(Language(locale.clone()));
            }
        };
        let mut locale = Locale { id: self.0.id.clone(), extensions: icu_locale_core::extensions::Extensions::new() };
        push(&locale);
        locale.id.variants = icu_locale_core::subtags::Variants::new();
        push(&locale);
        locale.id.region = None;
        push(&locale);
        locale.id.script = None;
        push(&locale);
        out
    }
}

/// A [`Language`](crate::intl::Language) from a literal tag:
/// `language!("de-CH")`. A tag that is not one does not compile.
#[macro_export]
macro_rules! language {
    ($tag:literal) => {
        $crate::intl::Language::from_locale($crate::__private::icu_locale_core::locale!($tag))
    };
}

/// CLDR's plural categories: the forms a language's nouns take with a
/// number. Each language uses some of them, and every one uses `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluralCategory {
    /// The form for zero, in languages with one (Arabic, Latvian).
    Zero,
    /// The singular form (`1 file`).
    One,
    /// The dual form, in languages with one (Arabic, Welsh).
    Two,
    /// The form for small numbers, in languages with one (Polish, Russian, Czech).
    Few,
    /// The form for larger numbers, in languages with one (Polish, Russian, Arabic).
    Many,
    /// The general form, used by every language (`2 files`).
    Other,
}

impl From<icu_plurals::PluralCategory> for PluralCategory {
    fn from(category: icu_plurals::PluralCategory) -> Self {
        match category {
            icu_plurals::PluralCategory::Zero => PluralCategory::Zero,
            icu_plurals::PluralCategory::One => PluralCategory::One,
            icu_plurals::PluralCategory::Two => PluralCategory::Two,
            icu_plurals::PluralCategory::Few => PluralCategory::Few,
            icu_plurals::PluralCategory::Many => PluralCategory::Many,
            icu_plurals::PluralCategory::Other => PluralCategory::Other,
        }
    }
}

/// A number as it is shown: an integer, or a decimal with its fraction
/// digits. Plural rules read the digits shown ("1.0 files" is plural in
/// English), and a region formats them.
#[derive(Clone, Debug, PartialEq)]
pub struct Quantity(Decimal);

impl Quantity {
    /// `value` shown with `fraction_digits` digits after the decimal
    /// separator, rounded half to even. `None` when it is not finite.
    pub fn decimal(value: f64, fraction_digits: u8) -> Option<Self> {
        Decimal::try_from_f64(value, FloatPrecision::Magnitude(-i16::from(fraction_digits))).ok().map(Quantity)
    }

    /// `value` with the digits that tell it from its neighbors (the
    /// shortest that read back as it). `None` when it is not finite.
    pub fn shortest(value: f64) -> Option<Self> {
        Decimal::try_from_f64(value, FloatPrecision::RoundTrip).ok().map(Quantity)
    }
}

// A message that holds one is compared and hashed by its digits.
impl Eq for Quantity {}

impl core::hash::Hash for Quantity {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.0.to_string().hash(state);
    }
}

macro_rules! quantities {
    ($($ty:ty),*) => {
        $(impl From<$ty> for Quantity {
            fn from(value: $ty) -> Self {
                Quantity(Decimal::from(value))
            }
        })*
    };
}

quantities!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

/// The plural category of `quantity` things in `language` ("3 files"). A
/// language CLDR has no rules for takes `Other`.
pub fn plural(language: &Language, quantity: impl Into<Quantity>) -> PluralCategory {
    match icu_plurals::PluralRules::try_new_cardinal((&language.0).into()) {
        Ok(rules) => rules.category_for(&quantity.into().0).into(),
        Err(_) => PluralCategory::Other,
    }
}

/// The plural category of the `quantity`th thing in `language` ("3rd file").
pub fn ordinal(language: &Language, quantity: impl Into<Quantity>) -> PluralCategory {
    match icu_plurals::PluralRules::try_new_ordinal((&language.0).into()) {
        Ok(rules) => rules.category_for(&quantity.into().0).into(),
        Err(_) => PluralCategory::Other,
    }
}

// The formatting region.

/// The region a scope provides for what is under it.
struct RegionPart(Rc<RefCell<Language>>);

/// The value `env::provide(env::Region, ..)` provides.
pub(crate) fn rx_region(region: Language) -> impl core::any::Any { RegionPart(Rc::new(RefCell::new(region))) }

pub(crate) fn live_region(region: Rc<RefCell<Language>>) -> impl core::any::Any { RegionPart(region) }

crate::local::app_local! {
    static HOST_REGION: RefCell<Option<Language>> = RefCell::new(None);
}

/// The region numbers, dates and lists are written for where no scope
/// provides one: a host sets it from the platform (the browser's language,
/// the system's formats).
pub(crate) fn set_region(region: Language) {
    HOST_REGION.with(|cell| *cell.borrow_mut() = Some(region));
    // What formats numbers, dates and lists runs again.
    crate::rx::env::changed(crate::rx::env::Env::Region);
}

/// The formatting region where this runs: the nearest one a scope provides
/// ([`env::provide`](crate::env::provide)), else the host's ([`env::set`](crate::env::set)), else English.
pub fn region() -> Language {
    crate::strings::note_locale_read();
    crate::rx::with_context::<RegionPart, _>(|part| part.0.borrow().clone())
        .or_else(|| HOST_REGION.with(|cell| cell.borrow().clone()))
        .unwrap_or_else(Language::english)
}



/// `quantity` written for the region here ([`region`]): its digits, its
/// decimal separator and its grouping (`1,234.5`, `1.234,5`, `1 234,5`).
pub fn number(quantity: impl Into<Quantity>) -> String {
    number_in(&region(), quantity)
}

/// [`number`], for `region`.
pub fn number_in(region: &Language, quantity: impl Into<Quantity>) -> String {
    let quantity = quantity.into();
    match icu_decimal::DecimalFormatter::try_new((&region.0).into(), Default::default()) {
        Ok(formatter) => formatter.format(&quantity.0).to_string(),
        Err(_) => quantity.0.to_string(),
    }
}

mod zoned;
pub use zoned::{TimeZone, ZonedDateTime};

/// A day of the ISO calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

impl Date {
    /// The day `year`-`month`-`day`, when there is one (months and days
    /// from 1; 2026-02-30 is none).
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        icu_datetime::input::Date::try_new_iso(year, month, day).ok()?;
        Some(Date { year, month, day })
    }

    /// The year, in the ISO calendar.
    pub fn year(self) -> i32 { self.year }

    /// The month, from 1.
    pub fn month(self) -> u8 { self.month }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 { self.day }

    /// How many days `month` of `year` has.
    pub fn days_in_month(year: i32, month: u8) -> u8 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
            _ => 28,
        }
    }

    /// Days since 1970-01-01 (negative before), the civil-day count.
    fn ordinal(self) -> i64 {
        let y = self.year as i64 - if self.month <= 2 { 1 } else { 0 };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = self.month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn from_ordinal(days: i64) -> Date {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as i32;
        Date { year, month, day }
    }

    /// Its day of the week: 0 for Monday through 6 for Sunday.
    pub fn weekday(self) -> u8 { (self.ordinal() + 3).rem_euclid(7) as u8 }

    /// `days` later (earlier when negative).
    pub fn add_days(self, days: i32) -> Date { Date::from_ordinal(self.ordinal() + days as i64) }

    /// `months` later (earlier when negative), on the same day or the
    /// month's last when it has fewer.
    pub fn add_months(self, months: i32) -> Date {
        let index = self.year as i64 * 12 + (self.month as i64 - 1) + months as i64;
        let (year, month) = (index.div_euclid(12) as i32, (index.rem_euclid(12) + 1) as u8);
        Date { year, month, day: self.day.min(Date::days_in_month(year, month)) }
    }

    /// The first of its month.
    pub fn first_of_month(self) -> Date { Date { day: 1, ..self } }

    /// How many days after `other` it is (negative when before).
    pub fn days_since(self, other: Date) -> i64 { self.ordinal() - other.ordinal() }
}

/// A day of the week, numbered as [`Date::weekday`] counts (`as u8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weekday {
    /// 0.
    Monday,
    /// 1.
    Tuesday,
    /// 2.
    Wednesday,
    /// 3.
    Thursday,
    /// 4.
    Friday,
    /// 5.
    Saturday,
    /// 6.
    Sunday,
}

/// The day weeks start on for the region here, as [`Date::weekday`]
/// counts: Sunday (6) in the United States, Monday (0) in most of Europe.
pub fn first_weekday() -> u8 {
    first_weekday_in(&region())
}

/// [`first_weekday`], for `region`.
pub fn first_weekday_in(region: &Language) -> u8 {
    use icu_calendar::types::Weekday;
    let Ok(info) = icu_calendar::week::WeekInformation::try_new((&region.0).into()) else { return 0 };
    match info.first_weekday {
        Weekday::Monday => 0,
        Weekday::Tuesday => 1,
        Weekday::Wednesday => 2,
        Weekday::Thursday => 3,
        Weekday::Friday => 4,
        Weekday::Saturday => 5,
        Weekday::Sunday => 6,
    }
}

/// The Unicode calendar algorithm identifiers used by ICU.
pub use icu_datetime::preferences::CalendarAlgorithm;

/// What of a date a heading or a picker names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DatePart {
    /// The month and year: `December 2026`.
    MonthYear,
    /// The month alone: `December`, or abbreviated `Dec`.
    Month {
        /// Whether the name is abbreviated.
        short: bool,
    },
    /// The year: `2026`.
    Year,
    /// The day of the week, abbreviated: `Tue`.
    Weekday,
}

/// `part` of `date`, written for the region here.
pub fn date_part(date: Date, part: DatePart) -> String {
    date_part_in(&region(), date, part)
}

/// [`date_part`], for `region`.
pub fn date_part_in(region: &Language, date: Date, part: DatePart) -> String {
    date_part_with_calendar(region, date, part, None)
}

pub(crate) fn date_part_with_calendar(region: &Language, date: Date, part: DatePart,
    calendar: Option<icu_datetime::preferences::CalendarAlgorithm>) -> String {
    use icu_datetime::DateTimeFormatter;
    use icu_datetime::fieldsets::{E, M, Y, YM};
    let Ok(day) = icu_datetime::input::Date::try_new_iso(date.year, date.month, date.day) else { return alloc::format!("{:04}-{:02}", date.year, date.month) };
    let mut prefs = icu_datetime::DateTimeFormatterPreferences::from(&region.0);
    if let Some(calendar) = calendar { prefs.calendar_algorithm = Some(calendar); }
    let written = match part {
        DatePart::MonthYear => DateTimeFormatter::try_new(prefs, YM::long()).map(|f| f.format(&day).to_string()),
        DatePart::Month { short: false } => DateTimeFormatter::try_new(prefs, M::long()).map(|f| f.format(&day).to_string()),
        DatePart::Month { short: true } => DateTimeFormatter::try_new(prefs, M::medium()).map(|f| f.format(&day).to_string()),
        DatePart::Year => DateTimeFormatter::try_new(prefs, Y::long()).map(|f| f.format(&day).to_string()),
        DatePart::Weekday => DateTimeFormatter::try_new(prefs, E::short()).map(|f| f.format(&day).to_string()),
    };
    written.unwrap_or_else(|_| alloc::format!("{:04}-{:02}", date.year, date.month))
}

/// CLDR's narrow weekday (EEEEE) for seven-column grids where even
/// the abbreviated weekday is a full word, as in Arabic.
pub(crate) fn narrow_weekday(date: Date) -> Option<String> {
    use icu_datetime::pattern::{DateTimePattern, FixedCalendarDateTimeNames};
    use writeable::TryWriteable;
    let day = icu_datetime::input::Date::try_new_gregorian(date.year, date.month, date.day).ok()?;
    let pattern: DateTimePattern = "EEEEE".parse().ok()?;
    let mut names = FixedCalendarDateTimeNames::<icu_calendar::Gregorian, icu_datetime::fieldsets::enums::DateFieldSet>::try_new((&region().0).into()).ok()?;
    let formatter = names.include_for_pattern(&pattern).ok()?;
    Some(formatter.format(&day).try_write_to_string().ok()?.into_owned())
}

/// How much of a date is written out (ECMA-402's `dateStyle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum DateStyle {
    /// Numbers only: `12/1/26`, `01.12.26`.
    Short,
    /// An abbreviated month: `Dec 1, 2026`, `01.12.2026`.
    #[default]
    Medium,
    /// The month in full: `December 1, 2026`, `1. Dezember 2026`.
    Long,
    /// With the day of the week: `Tuesday, December 1, 2026`.
    Full,
}

/// `date` written for the region here ([`region`]).
pub fn date(date: Date, style: DateStyle) -> String {
    date_in(&region(), date, style)
}

/// [`date`], for `region`.
pub fn date_in(region: &Language, date: Date, style: DateStyle) -> String {
    date_with_calendar(region, date, style, None)
}

pub(crate) fn date_with_calendar(region: &Language, date: Date, style: DateStyle,
    calendar: Option<icu_datetime::preferences::CalendarAlgorithm>) -> String {
    use icu_datetime::DateTimeFormatter;
    use icu_datetime::fieldsets::{YMD, YMDE};
    let plain = || alloc::format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
    let Ok(day) = icu_datetime::input::Date::try_new_iso(date.year, date.month, date.day) else { return plain() };
    let mut prefs = icu_datetime::DateTimeFormatterPreferences::from(&region.0);
    if let Some(calendar) = calendar { prefs.calendar_algorithm = Some(calendar); }
    // A field set a style, each its own type: only its patterns are linked.
    let written = match style {
        DateStyle::Short => DateTimeFormatter::try_new(prefs, YMD::short()).map(|f| f.format(&day).to_string()),
        DateStyle::Medium => DateTimeFormatter::try_new(prefs, YMD::medium()).map(|f| f.format(&day).to_string()),
        DateStyle::Long => DateTimeFormatter::try_new(prefs, YMD::long()).map(|f| f.format(&day).to_string()),
        DateStyle::Full => DateTimeFormatter::try_new(prefs, YMDE::long()).map(|f| f.format(&day).to_string()),
    };
    written.unwrap_or_else(|_| plain())
}

/// The direction `text` reads in, by its first strong character: HTML's
/// `dir="auto"`, Unicode's rules P2 and P3 (UAX #9). A Latin, Greek,
/// Cyrillic or CJK letter makes it left to right; a Hebrew, Arabic or
/// other right-to-left letter, right to left. Digits, spaces and
/// punctuation are neutral and skipped, as is text inside an isolate
/// (U+2066 to U+2069), so `"123 שלום"` is right to left. `None` when
/// nothing in it is strong (`""`, `"123"`, `"!?"`): the caller's direction
/// stands.
///
/// ```
/// use craft_ui::intl::direction;
/// use craft_ui::style::Dir;
///
/// assert_eq!(direction("Hello مرحبا"), Some(Dir::Ltr));
/// assert_eq!(direction("... مرحبا Hello"), Some(Dir::Rtl));
/// assert_eq!(direction("12345"), None);
/// ```
pub fn direction(text: &str) -> Option<Dir> {
    use unicode_bidi::BidiClass::{AL, FSI, L, LRI, PDI, R, RLI};
    let mut isolated = 0u32;
    for c in text.chars() {
        match unicode_bidi::bidi_class(c) {
            LRI | RLI | FSI => isolated += 1,
            PDI => isolated = isolated.saturating_sub(1),
            _ if isolated > 0 => {}
            L => return Some(Dir::Ltr),
            R | AL => return Some(Dir::Rtl),
            _ => {}
        }
    }
    None
}

/// Each paragraph of `text` (its lines between hard breaks, `\n`) with
/// its byte range and its direction by [`direction`]. A paragraph with
/// nothing strong in it, an empty one say, keeps the one before it, so a
/// new line typed after Arabic starts on the right; the first falls back
/// to `base`.
fn paragraph_directions(text: &str, base: Dir) -> impl Iterator<Item = (core::ops::Range<usize>, Dir)> + '_ {
    let mut start = 0;
    let mut last = base;
    text.split('\n').map(move |paragraph| {
        let range = start..start + paragraph.len();
        start = range.end + 1;
        last = direction(paragraph).unwrap_or(last);
        (range, last)
    })
}

/// The direction of line `line` (counting from 0, between hard breaks
/// `\n`) of `text`, an editor's content say, by its first strong
/// character ([`direction`]). A line with none takes the direction of the
/// line before it; the first line, and a line past the end, take `base`
/// (the element's direction). An editor starts the line, and puts its
/// caret, on that direction's side.
///
/// ```
/// use craft_ui::intl::line_direction;
/// use craft_ui::style::Dir;
///
/// let text = "مرحبا\n\nWorld";
/// assert_eq!(line_direction(text, 0, Dir::Ltr), Dir::Rtl);
/// assert_eq!(line_direction(text, 1, Dir::Ltr), Dir::Rtl, "empty: the line before's");
/// assert_eq!(line_direction(text, 2, Dir::Ltr), Dir::Ltr);
/// ```
pub fn line_direction(text: &str, line: usize, base: Dir) -> Dir {
    paragraph_directions(text, base).nth(line).map_or(base, |(_, dir)| dir)
}

/// The direction of the line of `text` that byte `byte` is on, as
/// [`line_direction`] finds it: a `\n` belongs to the line it ends, and a
/// byte past the end to the last line.
///
/// ```
/// use craft_ui::intl::direction_at;
/// use craft_ui::style::Dir;
///
/// let text = "Hello\nשלום";
/// assert_eq!(direction_at(text, 5, Dir::Ltr), Dir::Ltr);
/// assert_eq!(direction_at(text, 6, Dir::Ltr), Dir::Rtl);
/// ```
pub fn direction_at(text: &str, byte: usize, base: Dir) -> Dir {
    let byte = byte.min(text.len());
    paragraph_directions(text, base).find(|(range, _)| byte <= range.end).map_or(base, |(_, dir)| dir)
}

/// How a list's items are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ListKind {
    /// All of them: `a, b, and c`.
    #[default]
    And,
    /// One of them: `a, b, or c`.
    Or,
    /// Parts of one measure: `3 ft, 7 in`.
    Unit,
}

/// `items` joined for the region here ([`region`]): `a, b und c`.
pub fn list<I: AsRef<str>>(items: &[I], kind: ListKind) -> String {
    list_in(&region(), items, kind)
}

/// [`list`], for `region`.
pub fn list_in<I: AsRef<str>>(region: &Language, items: &[I], kind: ListKind) -> String {
    use icu_list::ListFormatter;
    let options = icu_list::options::ListFormatterOptions::default();
    let prefs = (&region.0).into();
    let formatter = match kind {
        ListKind::And => ListFormatter::try_new_and(prefs, options),
        ListKind::Or => ListFormatter::try_new_or(prefs, options),
        ListKind::Unit => ListFormatter::try_new_unit(prefs, options),
    };
    match formatter {
        Ok(formatter) => formatter.format(items.iter().map(AsRef::as_ref)).to_string(),
        Err(_) => items.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(", "),
    }
}

// Inserted values: a message's date or quantity is written for the region.

impl MessageArg for Date {
    /// For the region where the message is shown, whatever its language.
    fn english(&self) -> String {
        date(*self, DateStyle::Medium)
    }

    fn encode(&self) -> String {
        alloc::format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    fn decode(key: &str) -> Option<Self> {
        let mut parts = key.trim().splitn(3, '-');
        // A year before 1 is written with its sign: not a key this reads.
        let (year, month, day) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        Date::new(year, month, day)
    }
}

impl MessageArg for Quantity {
    /// For the region where the message is shown, whatever its language.
    fn english(&self) -> String {
        number(self.clone())
    }

    fn encode(&self) -> String {
        self.0.to_string()
    }

    fn decode(key: &str) -> Option<Self> {
        Decimal::try_from_str(key.trim()).ok().map(Quantity)
    }
}

// Negotiation.

/// The strings an app has for the messages of type `M`, by language.
pub struct Catalog<M> {
    entries: Vec<(Language, SharedStrings<M>)>,
}

impl<M: Message> Default for Catalog<M> {
    fn default() -> Self {
        Catalog { entries: Vec::new() }
    }
}

impl<M: Message> Catalog<M> {
    /// An empty catalog.
    pub fn new() -> Self {
        Self::default()
    }

    /// With `strings` for `language`. They may answer only some messages
    /// ([`Strings::has`]): a regional variant holds what differs from its
    /// language, and the chain passes the rest on.
    pub fn with(mut self, language: Language, strings: impl Strings<M>) -> Self {
        self.entries.push((language, Rc::new(strings)));
        self
    }

    /// The languages it has strings for, as added.
    pub fn languages(&self) -> impl Iterator<Item = &Language> {
        self.entries.iter().map(|(language, _)| language)
    }

    /// The strings to show someone who asks for `requested`, most wanted
    /// first. Each request contributes its own strings where the catalog
    /// has them and then those of the less specific languages it stands for
    /// ([`Language::chain`]: `de-CH`, then `de`), before the next request's;
    /// the messages' English is under all of them. A message one of them
    /// lacks is answered by the next, message by message.
    pub fn negotiate(&self, requested: &[Language]) -> Negotiated<M> {
        let mut chain: Vec<(Language, SharedStrings<M>)> = Vec::new();
        for request in requested {
            for candidate in request.chain() {
                if chain.iter().any(|(taken, _)| *taken == candidate) {
                    continue;
                }
                if let Some((language, strings)) = self.entries.iter().find(|(language, _)| *language == candidate) {
                    chain.push((language.clone(), strings.clone()));
                }
            }
        }
        Negotiated { chain }
    }
}

/// A chain of strings from a [`Catalog`], for the languages someone asked
/// for: provide it like any other strings (`provide_strings`).
pub struct Negotiated<M> {
    chain: Vec<(Language, SharedStrings<M>)>,
}

impl<M> Negotiated<M> {
    /// The languages in the chain, first asked first. Empty: English only.
    pub fn languages(&self) -> impl Iterator<Item = &Language> {
        self.chain.iter().map(|(language, _)| language)
    }
}

impl<M: Message> Strings<M> for Negotiated<M> {
    fn text(&self, message: &M) -> String {
        match self.chain.iter().find(|(_, strings)| strings.has(message)) {
            Some((_, strings)) => strings.text(message),
            None => message.english_marked(),
        }
    }

    /// From the first language that has the message and this text of it.
    fn part(&self, message: &M, part: crate::strings::MessagePart) -> Option<String> {
        self.chain.iter()
            .filter(|(_, strings)| strings.has(message))
            .find_map(|(_, strings)| strings.part(message, part))
            .or_else(|| message.english_part(part))
    }
}

/// `text` folded for matching by its letters alone, in no language's
/// way: lower case, and a Latin letter's accent dropped (`"Éclair"` and
/// `"eclair"` fold alike). What a typeahead compares, as React Aria's
/// `Intl.Collator` with `sensitivity: 'base'` does for these letters.
///
/// ```
/// use craft_ui::intl::fold;
///
/// assert_eq!(fold("Crème Brûlée"), "creme brulee");
/// assert!(fold("Ärger").starts_with(&fold("ar")));
/// ```
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        for lower in c.to_lowercase() {
            match unaccented(lower) {
                Some(base) => out.push_str(base),
                None => out.push(lower),
            }
        }
    }
    out
}

/// A lower-case Latin letter with an accent, as its letters without
/// (Latin-1 Supplement and Latin Extended-A); `None` for any other.
fn unaccented(c: char) -> Option<&'static str> {
    Some(match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĳ' => "ij",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŉ' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ſ' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' => "t",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

#[cfg(test)]
mod calendar_tests {
    use super::*;

    /// GPUI's `test_days_in_month`.
    #[test]
    fn months_have_their_days_and_february_leaps() {
        assert_eq!(Date::days_in_month(2026, 1), 31);
        assert_eq!(Date::days_in_month(2026, 4), 30);
        assert_eq!(Date::days_in_month(2026, 2), 28);
        assert_eq!(Date::days_in_month(2024, 2), 29);
        assert_eq!(Date::days_in_month(1900, 2), 28);
        assert_eq!(Date::days_in_month(2000, 2), 29);
    }

    #[test]
    fn weekdays_and_arithmetic_cross_months_and_years() {
        let d = Date::new(2026, 12, 4).unwrap();
        assert_eq!(d.weekday(), 4, "a Friday");
        assert_eq!(Date::new(1970, 1, 1).unwrap().weekday(), 3, "a Thursday");
        assert_eq!(d.add_days(28), Date::new(2027, 1, 1).unwrap());
        assert_eq!(d.add_days(-4), Date::new(2026, 11, 30).unwrap());
        assert_eq!(Date::new(2026, 1, 31).unwrap().add_months(1), Date::new(2026, 2, 28).unwrap(), "the month's last day");
        assert_eq!(d.add_months(-12), Date::new(2025, 12, 4).unwrap());
        assert_eq!(Date::new(2027, 1, 1).unwrap().days_since(d), 28);
    }

    #[test]
    fn weeks_start_where_the_region_says() {
        assert_eq!(first_weekday_in(&Language::parse("en-US").unwrap()), 6, "Sunday");
        assert_eq!(first_weekday_in(&Language::parse("de-DE").unwrap()), 0, "Monday");
        assert_eq!(date_part_in(&Language::parse("en-US").unwrap(), Date::new(2026, 12, 4).unwrap(), DatePart::MonthYear), "December 2026");
    }
}
