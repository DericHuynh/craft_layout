//! Localization (`STYLING.md` §5, phase K): languages, plural categories,
//! a formatting region for numbers, dates and lists, and the chain of
//! strings a user's requested languages make.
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

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::name::Message;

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
    Zero,
    One,
    Two,
    Few,
    Many,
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
struct RegionPart(Language);

/// The value `env::provide(env::Region, ..)` provides.
pub(crate) fn rx_region(region: Language) -> impl core::any::Any { RegionPart(region) }

crate::local::ui_local! {
    static HOST_REGION: RefCell<Option<Language>> = const { RefCell::new(None) };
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
    crate::rx::with_context::<RegionPart, _>(|part| part.0.clone())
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

    pub fn year(self) -> i32 { self.year }

    pub fn month(self) -> u8 { self.month }

    pub fn day(self) -> u8 { self.day }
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
    use icu_datetime::DateTimeFormatter;
    use icu_datetime::fieldsets::{YMD, YMDE};
    let plain = || alloc::format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
    let Ok(day) = icu_datetime::input::Date::try_new_iso(date.year, date.month, date.day) else { return plain() };
    let prefs = (&region.0).into();
    // A field set a style, each its own type: only its patterns are linked.
    let written = match style {
        DateStyle::Short => DateTimeFormatter::try_new(prefs, YMD::short()).map(|f| f.format(&day).to_string()),
        DateStyle::Medium => DateTimeFormatter::try_new(prefs, YMD::medium()).map(|f| f.format(&day).to_string()),
        DateStyle::Long => DateTimeFormatter::try_new(prefs, YMD::long()).map(|f| f.format(&day).to_string()),
        DateStyle::Full => DateTimeFormatter::try_new(prefs, YMDE::long()).map(|f| f.format(&day).to_string()),
    };
    written.unwrap_or_else(|_| plain())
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
