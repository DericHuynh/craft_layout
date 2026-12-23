use super::{Binding, Bound, CalendarSystem, Ctx, IntoBinding, Ui, View, div};
use super::{Disable, HourCycle, Labeled, Time, TimeField, TimePrecision};
use super::calendar_system::Gregorian;
use crate::style::{StyleRefinement, Styled};
use crate::rx::Nested;
use crate::a11y::{Role, State};
use crate::intl::{Date, DatePart, TimeZone, ZonedDateTime};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::vec::Vec;

/// The years a page of the year view shows: five across, four down.
const YEARS: i32 = 20;

/// A span of days, from `start` to `end` (until it is picked, none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DateRange {
    /// The first day.
    pub start: Date,
    /// The last day, once picked.
    pub end: Option<Date>,
}

/// A date range with independently editable wall-clock times for its endpoints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DateTimeRange {
    /// The calendar dates, once the start has been picked or entered.
    pub dates: Option<DateRange>,
    /// The start time, which can be entered before its date.
    pub start_time: Option<Time>,
    /// The end time, which can be entered before its date.
    pub end_time: Option<Time>,
}

/// What a [`Calendar`] picks into: one day, a range, or several separate days.
pub trait DateValue: Clone + PartialEq + 'static {
    /// More than one day can be selected at once.
    const MULTIPLE: bool = false;
    /// Whether this selection carries clock times that a picker completes on close.
    const HAS_TIME: bool = false;
    /// `day` picked.
    fn pick(&mut self, day: Date);
    /// The timezone of this value, when it includes one.
    fn time_zone(&self) -> Option<TimeZone> { None }
    /// Pick a day, using the display zone if an empty value needs a time zone.
    /// Returns whether the pick could be stored.
    fn pick_with_zone(&mut self, day: Date, _zone: Option<&TimeZone>) -> bool {
        self.pick(day);
        true
    }
    /// All days changed by a single pick, checked against date limits and exclusions.
    fn selection_span(&self, day: Date) -> (Date, Date) { (day, day) }
    /// Whether `day` is picked (a range's ends).
    fn picked(&self, day: Date) -> bool;
    /// Whether `day` lies within a picked range, between its ends.
    fn between(&self, day: Date) -> bool;
    /// Whether it is whole: a day, or a range with its end.
    fn complete(&self) -> bool;
    /// Whether a required date picker has an entire value to submit.
    fn ready_to_submit(&self) -> bool { self.complete() }
    /// Fill any time left unset when a picker closes over a complete date selection.
    fn finish_times(&mut self, _: Time) {}
    /// The day it shows first.
    fn anchor(&self) -> Option<Date>;
    /// The start of a range awaiting its end.
    fn pending_start(&self) -> Option<Date> { None }
    /// It written for the region here (a date picker's field), or `None`
    /// while nothing is picked.
    fn written(&self) -> Option<alloc::string::String>;
}

impl DateValue for Option<Date> {
    fn pick(&mut self, day: Date) { *self = Some(day); }
    fn picked(&self, day: Date) -> bool { *self == Some(day) }
    fn between(&self, _: Date) -> bool { false }
    fn complete(&self) -> bool { self.is_some() }
    fn anchor(&self) -> Option<Date> { *self }
    fn written(&self) -> Option<alloc::string::String> { self.map(|d| crate::intl::date(d, crate::intl::DateStyle::Medium)) }
}

impl DateValue for Option<ZonedDateTime> {
    fn pick(&mut self, day: Date) { self.pick_with_zone(day, None); }
    fn time_zone(&self) -> Option<TimeZone> { self.as_ref().map(ZonedDateTime::time_zone) }
    fn pick_with_zone(&mut self, day: Date, zone: Option<&TimeZone>) -> bool {
        let next = match self {
            Some(value) => value.with_date(day),
            None => ZonedDateTime::at(day, 0, 0, 0, zone.unwrap_or(&TimeZone::utc())),
        };
        let Some(next) = next.filter(|next| next.date() == day) else { return false; };
        *self = Some(next);
        true
    }
    fn picked(&self, day: Date) -> bool { self.as_ref().is_some_and(|value| value.date() == day) }
    fn between(&self, _: Date) -> bool { false }
    fn complete(&self) -> bool { self.is_some() }
    fn anchor(&self) -> Option<Date> { self.as_ref().map(ZonedDateTime::date) }
    fn written(&self) -> Option<alloc::string::String> {
        self.anchor().map(|day| crate::intl::date(day, crate::intl::DateStyle::Medium))
    }
}

impl DateValue for Option<DateRange> {
    const MULTIPLE: bool = true;

    fn pick(&mut self, day: Date) {
        *self = Some(match *self {
            Some(DateRange { start, end: None }) if day >= start => DateRange { start, end: Some(day) },
            _ => DateRange { start: day, end: None },
        });
    }
    fn picked(&self, day: Date) -> bool { self.is_some_and(|r| r.start == day || r.end == Some(day)) }
    fn between(&self, day: Date) -> bool { self.is_some_and(|r| r.end.is_some_and(|end| day > r.start && day < end)) }
    fn complete(&self) -> bool { self.is_some_and(|r| r.end.is_some()) }
    fn anchor(&self) -> Option<Date> { self.map(|r| r.start) }
    fn pending_start(&self) -> Option<Date> { self.filter(|range| range.end.is_none()).map(|range| range.start) }
    fn written(&self) -> Option<alloc::string::String> {
        let r = (*self)?;
        let start = crate::intl::date(r.start, crate::intl::DateStyle::Medium);
        Some(match r.end { Some(end) => alloc::format!("{start} – {}", crate::intl::date(end, crate::intl::DateStyle::Medium)), None => alloc::format!("{start} –") })
    }
}

impl DateValue for DateTimeRange {
    const MULTIPLE: bool = true;
    const HAS_TIME: bool = true;

    fn pick(&mut self, day: Date) { self.dates.pick(day); }
    fn picked(&self, day: Date) -> bool { self.dates.picked(day) }
    fn between(&self, day: Date) -> bool { self.dates.between(day) }
    fn complete(&self) -> bool { self.dates.complete() }
    fn anchor(&self) -> Option<Date> { self.dates.anchor() }
    fn pending_start(&self) -> Option<Date> { self.dates.pending_start() }
    fn ready_to_submit(&self) -> bool {
        let (Some(DateRange { start, end: Some(end) }), Some(from), Some(to)) = (self.dates, self.start_time, self.end_time) else { return false };
        (start, from) <= (end, to)
    }
    fn finish_times(&mut self, placeholder: Time) {
        if self.dates.complete() {
            self.start_time.get_or_insert(placeholder);
            self.end_time.get_or_insert(placeholder);
        }
    }
    fn written(&self) -> Option<alloc::string::String> {
        let DateRange { start, end } = self.dates?;
        let endpoint = |day, time: Option<Time>| {
            let date = crate::intl::date(day, crate::intl::DateStyle::Medium);
            match time { Some(time) => alloc::format!("{date}, {}", time.localized()), None => date }
        };
        let from = endpoint(start, self.start_time);
        Some(match end { Some(day) => alloc::format!("{from} – {}", endpoint(day, self.end_time)), None => alloc::format!("{from} –") })
    }
}

impl DateValue for Vec<Date> {
    const MULTIPLE: bool = true;

    fn pick(&mut self, day: Date) {
        if self.contains(&day) { self.retain(|&selected| selected != day); }
        else { self.push(day); }
    }
    fn picked(&self, day: Date) -> bool { self.contains(&day) }
    fn between(&self, _: Date) -> bool { false }
    fn complete(&self) -> bool { !self.is_empty() }
    fn anchor(&self) -> Option<Date> { self.first().copied() }
    fn written(&self) -> Option<alloc::string::String> {
        use crate::intl::{DateStyle, ListKind, date, list};
        if self.is_empty() { return None; }
        let names = self.iter().map(|&day| date(day, DateStyle::Medium)).collect::<Vec<_>>();
        Some(list(&names, ListKind::And))
    }
}

/// The minimum number of weeks shown, to keep the normal grid height stable.
const WEEKS: i32 = 6;

/// Show at least six weeks, padding before the first day and after the last.
fn weeks(month: Date, next_month: Date, first_weekday: u8) -> Vec<[Date; 7]> {
    let start = start_of_week(month, first_weekday);
    let rows = WEEKS.max((next_month.days_since(start) as i32 + 6) / 7);
    (0..rows).map(|w| core::array::from_fn(|d| start.add_days(w * 7 + d as i32))).collect()
}

/// The first year of the page of years that shows `year`, within `years`
/// (pages start at the first year).
pub(crate) fn year_page(year: i32, years: (i32, i32)) -> i32 {
    years.0 + (year.clamp(years.0, years.1) - years.0) / YEARS * YEARS
}

/// Which grid the calendar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarView {
    /// A month's days.
    Day,
    /// A year's months.
    Month,
    /// A page of twenty years.
    Year,
}

/// Where to show the initial date in a calendar with several visible months.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarSelectionAlignment {
    /// Show the selected month first.
    #[default]
    Start,
    /// Show the selected month in the middle.
    Center,
    /// Show the selected month last.
    End,
}

impl CalendarSelectionAlignment {
    fn months_before(self, months: i32) -> i32 {
        match self {
            Self::Start => 0,
            Self::Center => (months - 1) / 2,
            Self::End => months - 1,
        }
    }
}

/// The dates shown in the calendar's day grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarDuration {
    /// A complete month.
    #[default]
    Month,
    /// This many consecutive days. Zero is treated as one day.
    Days(u8),
    /// This many consecutive weeks. Zero is treated as one week.
    Weeks(u8),
}

impl CalendarDuration {
    fn days(self) -> i32 {
        match self {
            Self::Month => 0,
            Self::Days(days) => i32::from(days.max(1)),
            Self::Weeks(weeks) => 7 * i32::from(weeks.max(1)),
        }
    }

    fn columns(self) -> i32 {
        match self {
            Self::Days(_) => self.days().min(7),
            _ => 7,
        }
    }

    fn starts_on_weekday(self) -> bool {
        matches!(self, Self::Weeks(_)) || matches!(self, Self::Days(days) if days > 7)
    }

    fn align_start(self, at: Date, weekday: u8) -> Date {
        if self.starts_on_weekday() { start_of_week(at, weekday) } else { at }
    }
}

pub(super) fn start_of_week(date: Date, weekday: u8) -> Date {
    date.add_days(-i32::from((date.weekday() + 7 - weekday) % 7))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DayPage {
    first: Date,
    duration: CalendarDuration,
}

impl DayPage {
    fn around(date: Date, duration: CalendarDuration, weekday: u8) -> Self {
        let middle = match duration {
            CalendarDuration::Month => 0,
            CalendarDuration::Days(_) => (duration.days() - 1) / 2,
            CalendarDuration::Weeks(_) => 7 * ((duration.days() / 7 - 1) / 2),
        };
        let first = duration.align_start(date, weekday).add_days(-middle);
        Self { first: duration.align_start(first, weekday), duration }
    }

    fn last(self) -> Date { self.first.add_days(self.duration.days() - 1) }

    fn reaches(self, date: Date, weekday: u8) -> Self {
        if date >= self.first && date <= self.last() { return self; }
        let first = if date < self.first {
            let span = if self.duration.starts_on_weekday() { self.duration.days() - 7 } else { self.duration.days() - 1 };
            date.add_days(-span)
        } else { date };
        let mut first = self.duration.align_start(first, weekday);
        if date >= first.add_days(self.duration.days()) {
            first = first.add_days(7);
        }
        Self { first, ..self }
    }

    fn shift(self, pages: i32) -> Self {
        Self { first: self.first.add_days(self.duration.days() * pages), ..self }
    }

    fn grid(self) -> Vec<Vec<Date>> {
        let columns = self.duration.columns();
        (0..self.duration.days()).step_by(columns as usize).map(|offset| {
            (offset..(offset + columns).min(self.duration.days())).map(|day| self.first.add_days(day)).collect()
        }).collect()
    }
}

fn day_range(page: DayPage, spoken: bool) -> crate::rx::Text {
    use crate::intl::{DateStyle, date, date_part, number, region};
    let (first, last) = (page.first, page.last());
    let date_label = if first == last { date(first, DateStyle::Long) } else {
        let region = region();
        let tag = region.tag();
        let compact_english = tag == "en" || tag == "en-US";
        let separator = if spoken && compact_english { " to " } else { " – " };
        if compact_english && first.year() == last.year() {
            let month = |day| date_part(day, DatePart::Month { short: false });
            let first = alloc::format!("{} {}", month(first), number(i64::from(first.day())));
            if page.first.month() == last.month() {
                alloc::format!("{first}{separator}{}, {}", number(i64::from(last.day())), date_part(last, DatePart::Year))
            } else { alloc::format!("{first}{separator}{}", date(last, DateStyle::Long)) }
        } else { alloc::format!("{}{separator}{}", date(first, DateStyle::Long), date(last, DateStyle::Long)) }
    };
    crate::strings::KitMessage::Formatted(date_label).into()
}

/// A month to pick days from.
///
/// A month to pick days from, after the kit's `Calendar`, and a field that
/// opens one, after its `DatePicker`.
///
/// The calendar shows a month's weeks from the region's first weekday,
/// always six of them so it keeps its height. The month shown is its own,
/// or kept where the app says ([`Calendar::visible_month`]), and
/// [`Calendar::on_month_change`] hears each change of it. Its
/// heading opens a view of the year's months, and from there of a page of
/// years; picking a year shows its months, picking a month its days. The
/// arrows beside the heading go back and on a month (a year, a page of
/// years), within the calendar's years.
///
/// The keys work as a date grid does: arrows move a day or a week, Page Up
/// and Page Down a month (a year with Shift), Home and End to the week's
/// ends, Enter or Space picks. Days the app rules out
/// ([`Calendar::disabled_dates`]) show but cannot be picked.
///
/// It picks into an `Option<Date>`, or a range into an `Option<DateRange>`:
/// a first pick starts the range, a second ends it (before the start, it
/// starts again there), and a pick after a whole range starts a new one.
/// It also picks into a `Vec<Date>` by toggling separate dates, or into an
/// `Option<ZonedDateTime>` by retaining the value's time and time zone.
pub struct Calendar<'b, V: DateValue> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, V>,
    system: Option<Box<dyn CalendarSystem + 'b>>,
    disabled: Option<Box<dyn Fn(Date) -> bool + 'b>>,
    unavailable_end: Option<Box<dyn Fn(Date, Date) -> bool + 'b>>,
    disabled_with: Option<super::Prop<'b, bool>>,
    error: Option<crate::rx::Text>,
    years: (i32, i32),
    min_date: Option<Date>,
    max_date: Option<Date>,
    on_select: Option<Box<dyn Fn(&mut Ui<'b>, &V) + 'b>>,
    on_month_change: Option<Box<dyn Fn(&mut Ui<'b>, Date) + 'b>>,
    view: Option<Binding<'b, CalendarView>>,
    month: Option<Date>,
    visible: Option<Binding<'b, Date>>,
    first_weekday: Option<u8>,
    duration: super::Prop<'b, CalendarDuration>,
    months: u8,
    alignment: CalendarSelectionAlignment,
    today: Option<Date>,
    time_zone: super::Prop<'b, Option<TimeZone>>,
    clock: Option<super::Rule<'b, ZonedDateTime>>,
    name: Option<crate::rx::Text>,
    description: Option<crate::rx::Text>,
    label_source: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    description_source: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    details_source: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V: DateValue> Styled for Calendar<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: DateValue> Calendar<'b, V> {
    /// A calendar over `value`: an `Option<Date>`, or an
    /// `Option<DateRange>` to pick ranges, or a `Vec<Date>` to toggle dates independently.
    pub fn new(value: impl IntoBinding<'b, V>) -> Self {
        Calendar { caps: Default::default(), value: value.into_binding(), system: None, disabled: None, unavailable_end: None, disabled_with: None, error: None, years: (1900, 2100), min_date: None, max_date: None, on_select: None, on_month_change: None, view: None, month: None, visible: None, first_weekday: None, duration: super::Prop::Const(CalendarDuration::Month), months: 1, alignment: CalendarSelectionAlignment::Start, today: None,
            time_zone: super::Prop::Const(None), clock: None, name: None, description: None,
            label_source: None, description_source: None, details_source: None, id: None, style: StyleRefinement::default() }
    }
    /// Use a different calendar for month boundaries, navigation, and names.
    /// Values, date bounds, and callbacks still use ISO civil days.
    pub fn calendar_system(mut self, system: impl CalendarSystem + 'b) -> Self {
        self.system = Some(Box::new(system));
        self
    }
    /// The day weeks start on (else the region's).
    pub fn first_day_of_week(mut self, day: crate::intl::Weekday) -> Self { self.first_weekday = Some(day as u8); self }
    /// Show a month, a run of days, or a run of weeks.
    pub fn visible_duration(mut self, duration: CalendarDuration) -> Self {
        self.duration = super::Prop::Const(duration);
        self
    }
    /// Change the duration while the calendar is mounted, keeping its focused date.
    pub fn visible_duration_with(mut self, duration: impl Fn(&Ctx<'b>) -> CalendarDuration + 'b) -> Self {
        self.duration = super::Prop::Rule(Box::new(duration));
        self
    }
    /// Show this many month grids together when showing complete months.
    /// Zero is treated as one month.
    pub fn visible_months(mut self, months: u8) -> Self { self.months = months.max(1); self }
    /// Place the initial selection within the visible months. An explicit
    /// [`Self::visible_month`] controls the first shown month instead.
    pub fn selection_alignment(mut self, alignment: CalendarSelectionAlignment) -> Self {
        self.alignment = alignment;
        self
    }
    /// The day marked as today, and opened on with nothing picked.
    pub fn today(mut self, day: Date) -> Self { self.today = Some(day); self }
    /// The zone in which today is marked. The default is the selected value's
    /// zone, then the host's local zone. An explicit [`Self::today`] wins.
    pub fn time_zone(mut self, zone: TimeZone) -> Self {
        self.time_zone = super::Prop::Const(Some(zone));
        self
    }
    /// Follow the given zone when it changes. `None` restores the default.
    pub fn time_zone_with(mut self, zone: impl Fn(&Ctx<'b>) -> Option<TimeZone> + 'b) -> Self {
        self.time_zone = super::Prop::Rule(Box::new(zone));
        self
    }
    /// Read the current instant and local zone from this rule. By default
    /// the calendar uses the host's clock.
    pub fn now_with(mut self, clock: impl Fn(&Ctx<'b>) -> ZonedDateTime + 'b) -> Self {
        self.clock = Some(Box::new(clock));
        self
    }
    /// Days `f` rules out: shown, but not picked.
    pub fn disabled_dates(mut self, f: impl Fn(Date) -> bool + 'b) -> Self { self.disabled = Some(Box::new(f)); self }
    /// Disable a proposed end while a range is in progress. The rule takes
    /// the picked start and the proposed end, in that order.
    pub fn unavailable_range_end(mut self, unavailable: impl Fn(Date, Date) -> bool + 'b) -> Self {
        self.unavailable_end = Some(Box::new(unavailable));
        self
    }
    /// Disables the whole calendar while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.disabled_with = Some(super::Prop::Rule(Box::new(f))); self }
    /// Marks the selected dates invalid and gives them an accessible error description.
    pub fn error(mut self, message: impl Into<crate::rx::Text>) -> Self { self.error = Some(message.into()); self }
    /// The ISO years it reaches, both included. A date bound overrides the
    /// corresponding year on that side.
    pub fn years(mut self, first: i32, last: i32) -> Self { self.years = (first.min(last), first.max(last)); self }
    /// The first selectable date. Dates before it cannot receive focus or be selected.
    pub fn min_date(mut self, first: Date) -> Self { self.min_date = Some(first); self }
    /// The last selectable date. Dates after it cannot receive focus or be selected.
    pub fn max_date(mut self, last: Date) -> Self { self.max_date = Some(last); self }
    /// Add a visible element's name to the calendar's accessible name.
    pub fn labelled_by_ref(mut self, target: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.label_source = Some(target);
        self
    }
    /// Take the calendar's accessible description from a visible element.
    pub fn described_by_ref(mut self, target: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.description_source = Some(target);
        self
    }
    /// Link to visible supplemental content, such as scheduling rules.
    pub fn details_ref(mut self, target: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.details_source = Some(target);
        self
    }
    /// Runs `f` when a pick makes the value whole: a day, or a range's end.
    pub fn on_select(mut self, f: impl Fn(&mut Ui<'b>, &V) + 'b) -> Self { self.on_select = Some(Box::new(f)); self }
    /// The month it opens on when nothing is picked (else today's).
    pub fn month(mut self, any_day: Date) -> Self { self.month = Some(any_day); self }
    /// The month it shows, as any day of it, kept where the app says: the
    /// app sets it to turn the calendar to that month, and the calendar
    /// writes the first of each month its arrows, keys and picks turn to.
    /// It opens on the month the place holds.
    pub fn visible_month(mut self, any_day: impl IntoBinding<'b, Date>) -> Self { self.visible = Some(any_day.into_binding()); self }
    /// Runs `f` with the first of the month shown each time it changes
    /// (its arrows, a key, a pick, or the app's [`visible_month`](Self::visible_month)):
    /// once per change, and not for the month it opens on.
    pub fn on_month_change(mut self, f: impl Fn(&mut Ui<'b>, Date) + 'b) -> Self { self.on_month_change = Some(Box::new(f)); self }
    /// Which grid it shows, kept where the app says.
    pub fn view(mut self, view: impl IntoBinding<'b, CalendarView>) -> Self { self.view = Some(view.into_binding()); self }
}

capabilities!([V: DateValue] Calendar<V>, caps => );

impl<'b, V: DateValue> crate::rx::Component<'b> for Calendar<'b, V> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let mut calendar = self;
        let style = core::mem::take(&mut calendar.style);
        super::restyle(calendar_view(cx, calendar), style)
    }
}

/// The day a calendar opens on with nothing picked: today, as the host
/// says; else 2000-01-01.
fn today() -> Date {
    crate::platform::today().or_else(|| Date::new(2000, 1, 1)).unwrap_or_else(|| unreachable!("2000-01-01 is a date"))
}

#[crate::view]
fn calendar_view<'b, V: DateValue>(cx: &mut Ui<'b>, calendar: Calendar<'b, V>) {
    let Calendar { caps, value, system, disabled, unavailable_end, disabled_with, error, years, min_date, max_date, on_select, on_month_change,
        view, month: opens, visible, first_weekday, duration, months: month_count, alignment, today: today_is, time_zone, clock,
        name, description, label_source, description_source, details_source, id, style: _ } = calendar;
    let first_year = max_date.map_or(years.0, |last| years.0.min(last.year()));
    let last_year = min_date.map_or(years.1, |first| years.1.max(first.year()));
    let first_date = min_date.or_else(|| Date::new(first_year, 1, 1)).expect("calendar minimum year is representable");
    let last_date = max_date.or_else(|| Date::new(last_year, 12, 31)).expect("calendar maximum year is representable");
    assert!(first_date <= last_date, "calendar minimum date must not follow its maximum date");
    let custom = system.is_some();
    let system: &'b dyn CalendarSystem = match system {
        Some(system) => &**cx.alloc(system),
        None => &Gregorian,
    };
    let (first_month, last_month) = (system.first_of_month(first_date), system.first_of_month(last_date));
    let years = (system.year(first_date), system.year(last_date));
    let contains = move |date: Date| (first_date..=last_date).contains(&date);
    let bounded_day = move |date: Date| date.clamp(first_date, last_date);
    let bounded_month = move |date: Date| system.first_of_month(date).clamp(first_month, last_month);
    let value: Bound<'b, V> = cx.place(value);
    let clock = &*cx.alloc(clock);
    let now = move |cx: &Ctx<'b>| match clock {
        Some(clock) => Some(clock(cx)),
        None => crate::platform::now(),
    };
    let explicit_zone = cx.val(time_zone);
    let zone = cx.derive(move |cx| explicit_zone.get(cx).clone().or_else(|| cx[value].time_zone()));
    let today = cx.derive(move |cx| today_is.unwrap_or_else(|| {
        let zone = cx[zone].as_ref();
        let Some(instant) = now(cx) else { return today(); };
        zone.map_or_else(|| instant.date(), |zone| instant.with_time_zone(zone).date())
    }));
    let unavailable_end = &*cx.alloc(unavailable_end);
    let blocked_end = move |cx: &Ctx<'b>, day| {
        cx[value].pending_start().zip(unavailable_end.as_ref()).is_some_and(|(start, off)| off(start, day))
    };
    let view: Bound<'b, CalendarView> = cx.place(view.unwrap_or_else(|| Binding::own(CalendarView::Day)));
    let excluded = disabled.map(|f| &**cx.alloc(f));
    let available = move |value: &V, day: Date| {
        let (start, end) = value.selection_span(day);
        start <= end && contains(start) && contains(end)
            && excluded.is_none_or(|off| !(0..=end.days_since(start)).any(|d| off(start.add_days(d as i32))))
    };
    let disabled = cx.disabled_flag(disabled_with);
    let error = error.map(|error| &*cx.alloc(error));
    let on_select: Option<&'b dyn Fn(&mut Ui<'b>, &V)> = match on_select { Some(f) => Some(&**cx.alloc(f)), None => None };
    let initial = bounded_day(cx[value].anchor().or(opens).unwrap_or(cx[today]));
    let duration = cx.val(duration);
    let initial_duration = *duration.get(cx);
    let month_count = i32::from(month_count);
    let first_weekday = first_weekday.unwrap_or_else(crate::intl::first_weekday);
    let grid_name = name.as_ref().map(|name| &*cx.alloc(name.clone()));
    let month_count_at = move |cx: &Ctx<'b>| if *duration.get(cx) == CalendarDuration::Month { month_count } else { 1 };
    let initial_month = system.add_months(system.first_of_month(initial), -alignment.months_before(month_count_at(cx)));
    let showing: Bound<'b, Date> = cx.place(visible.unwrap_or_else(|| Binding::own(bounded_month(initial_month))));
    let first = bounded_month(cx[showing]);
    let start = if initial >= first && initial < system.add_months(first, month_count_at(cx)) { initial } else { bounded_day(cx[showing]) };
    let month = cx.derive(move |cx| bounded_month(cx[showing]));
    // Each change of it heard once, not the month it opens on.
    if let Some(f) = on_month_change {
        let mut was: Option<Date> = None;
        cx.effect(move |cx| cx[month], move |cx, now| {
            if was.is_some_and(|was| was != now) { f(cx, now); }
            was = Some(now);
        });
    }
    // The day the keys move, the years' page.
    let cursor = cx.input(start);
    let short_page = cx.input(DayPage::around(start, initial_duration, first_weekday));
    let month_index = move |day: Date| day.days_since(system.first_of_month(day)) as i32;
    let date_in_month = move |day: Date, month: Date| {
        let last = system.add_months(month, 1).days_since(month) as i32 - 1;
        month.add_days(month_index(day).min(last))
    };
    let monthly_day = move |cx: &Ctx<'b>| {
        let month = cx[month];
        let day = cx[cursor];
        if day >= month && day < system.add_months(month, month_count) { day } else { bounded_day(date_in_month(day, month)) }
    };
    let active_day = cx.derive(move |cx| {
        if *duration.get(cx) == CalendarDuration::Month { monthly_day(cx) } else { cx[cursor] }
    });
    // A change in duration keeps the date, and realigns the new visible span.
    let mut previous_duration = initial_duration;
    cx.effect(move |cx| *duration.get(cx), move |cx, now| {
        if now == previous_duration { return; }
        let day = if previous_duration == CalendarDuration::Month { monthly_day(cx) } else { cx[cursor] };
        previous_duration = now;
        cx[cursor] = day;
        if now != CalendarDuration::Month { cx[showing] = system.first_of_month(day); }
        cx[short_page] = DayPage::around(day, now, first_weekday);
    });
    // A month written by an external controller also moves a short view.
    cx.effect(move |cx| cx[month], move |cx, now| {
        let duration = *duration.get(cx);
        if duration == CalendarDuration::Month || system.first_of_month(cx[cursor]) == now { return; }
        let day = bounded_day(date_in_month(cx[cursor], now));
        cx[cursor] = day;
        cx[short_page] = DayPage::around(day, duration, first_weekday);
    });
    let year_start = move |year| {
        let first = year_page(year, years);
        if max_date.is_some() { first.min(years.1.saturating_sub(YEARS - 1).max(years.0)) } else { first }
    };
    let page = cx.input(year_start(system.year(start)));
    let next_year_page = move |cx: &Ctx<'b>, forward| {
        year_start(if forward { cx[page].saturating_add(YEARS) } else { cx[page].saturating_sub(1) })
    };
    let move_day = move |cx: &mut Ctx<'b>, day: Date| {
        let day = bounded_day(day);
        cx[cursor] = day;
        if *duration.get(cx) == CalendarDuration::Month {
            if day < cx[month] {
                cx[showing] = system.first_of_month(day);
            } else if day >= system.add_months(cx[month], month_count) {
                cx[showing] = bounded_month(system.add_months(system.first_of_month(day), 1 - month_count));
            }
        } else {
            let next = cx[short_page].reaches(day, first_weekday);
            if next != cx[short_page] { cx[short_page] = next; }
            if system.first_of_month(day) != cx[month] { cx[showing] = system.first_of_month(day); }
        }
    };
    let this = cx.this();
    let pick = crate::rx::callback_with(move |cx, day: Date| {
        crate::rx::enter(cx, this, move |cx| {
            if disabled.holds(cx) || !contains(day) || blocked_end(cx, day) { return; }
            move_day(cx, day);
            if !available(&cx[value], day) { return; }
            let zone = cx[zone].clone().or_else(|| now(cx).map(|instant| instant.time_zone()));
            if !cx[value].pick_with_zone(day, zone.as_ref()) { return; }
            if cx[value].complete() && let Some(f) = on_select {
                let now = cx[value].clone();
                f(cx, &now);
            }
        });
    });
    let colors = crate::theme::colors();
    // Focus follows the cursor in the grid, once it has focus.
    let grid_focused = cx.input(false);
    let intersects = move |span: DayPage| span.first <= last_date && span.last() >= first_date;
    // Back and on: a month, a year, or a page of years within the bounds.
    let step = move |cx: &mut Ctx<'b>, forward: bool| {
        let sign = if forward { 1 } else { -1 };
        match cx[view] {
            CalendarView::Day if *duration.get(cx) != CalendarDuration::Month => {
                let window = cx[short_page].shift(sign);
                let day = cx[cursor].add_days(window.duration.days() * sign);
                cx[short_page] = window;
                move_day(cx, day);
            }
            CalendarView::Day => {
                let shift = sign * month_count;
                let to = bounded_month(system.add_months(cx[month], shift));
                cx[cursor] = bounded_day(system.add_months(cx[active_day], shift));
                cx[showing] = to;
            }
            CalendarView::Month => { cx[showing] = bounded_month(system.add_years(cx[month], sign)); }
            CalendarView::Year => cx[page] = next_year_page(cx, forward),
        }
    };
    let can_step = move |cx: &Ctx<'b>, forward: bool| !disabled.holds(cx) && match cx[view] {
        CalendarView::Day if *duration.get(cx) != CalendarDuration::Month => {
            intersects(cx[short_page].shift(if forward { 1 } else { -1 }))
        }
        CalendarView::Day => if forward { system.add_months(cx[month], month_count - 1) < last_month } else { cx[month] > first_month },
        CalendarView::Month => if forward { system.year(cx[month]) < years.1 } else { system.year(cx[month]) > years.0 },
        CalendarView::Year => next_year_page(cx, forward) != cx[page],
    };
    let arrow = move |forward: bool| {
        let (icon, label) = if forward { (crate::components::IconName::ChevronRight, crate::strings::KitMessage::Next) } else { (crate::components::IconName::ChevronLeft, crate::strings::KitMessage::Previous) };
        div().size_8().rounded_md().flex_row().items_center().justify_center().role(Role::Button).aria_label(label).focusable().cursor_pointer()
            .when(State::Hover, move |s| s.bg(colors.accent))
            .state(State::Disabled, move |cx| !can_step(cx, forward))
            .style_with(move |cx, s| if can_step(cx, forward) { s } else { s.opacity(0.4) })
            .on(crate::rx::Click, move |cx, _| if can_step(cx, forward) { step(cx, forward); })
            .child(crate::rx::icon(icon))
    };
    let visible_range = move |cx: &Ctx<'b>, spoken| {
        let first = cx[month];
        let last = system.add_months(first, month_count - 1);
        let full = |day| system.format_part(day, DatePart::MonthYear);
        if first == last { return full(first); }
        let en = matches!(crate::intl::region().tag().as_str(), "en" | "en-US");
        let separator = if spoken && en { " to " } else { " – " };
        let first = if en && system.format_part(first, DatePart::Year) == system.format_part(last, DatePart::Year) {
            system.format_part(first, DatePart::Month { short: false })
        } else { full(first) };
        alloc::format!("{first}{separator}{}", full(last))
    };
    let heading = div().px_2().h_8().rounded_md().flex_row().items_center().text_sm().font_medium().role(Role::Button).focusable().cursor_pointer()
        .disabled(move |cx| disabled.holds(cx))
        .when(State::Hover, move |s| s.bg(colors.accent))
        .on(crate::rx::Click, move |cx, _| {
            if disabled.holds(cx) { return; }
            let next = match cx[view] { CalendarView::Day => CalendarView::Month, CalendarView::Month | CalendarView::Year => CalendarView::Year };
            if next == CalendarView::Year { cx[page] = year_start(system.year(cx[month])); }
            cx[view] = next;
        })
        .child(crate::rx::text(move |cx| {
            if cx[view] == CalendarView::Day && *duration.get(cx) != CalendarDuration::Month { return day_range(cx[short_page], false); }
            crate::rx::Text::from(crate::strings::KitMessage::Formatted(match cx[view] {
            CalendarView::Day if custom => visible_range(cx, false),
            CalendarView::Day if month_count > 1 => alloc::format!("{} – {}",
                system.format_part(cx[month], DatePart::MonthYear),
                system.format_part(system.add_months(cx[month], month_count - 1), DatePart::MonthYear)),
            CalendarView::Day => system.format_part(cx[month], DatePart::MonthYear),
            CalendarView::Month => system.format_part(system.first_of_year(cx[month]), DatePart::Year),
            CalendarView::Year => alloc::format!("{} – {}", cx[page], (cx[page] + YEARS - 1).min(years.1)),
            }))
        }));
    let header = crate::rx::row().items_center().justify_between().child(arrow(false)).child(heading).child(arrow(true));
    let mut day_grids = crate::rx::row().w_full().flex_wrap().gap_2().justify_center()
        .on(crate::rx::FocusWithin, move |cx, &on| cx[grid_focused] = on)
        .on(crate::rx::KeyDown, move |cx, event| {
            use crate::events::Key;
            if disabled.holds(cx) { return; }
            let at = cx[active_day];
            let duration = *duration.get(cx);
            let day_view = matches!(duration, CalendarDuration::Days(_));
            let row = if day_view { duration.days() } else { 7 };
            let week = start_of_week(at, first_weekday);
            let first = if day_view { cx[short_page].first } else { week };
            let last = if day_view { cx[short_page].last() } else { week.add_days(6) };
            let page_key = |dir: i32| match duration {
                CalendarDuration::Month if event.modifiers.shift => system.add_years(at, dir),
                CalendarDuration::Month => system.add_months(at, dir * month_count),
                CalendarDuration::Days(_) => at.add_days(dir * row),
                CalendarDuration::Weeks(_) if event.modifiers.shift => system.add_months(at, dir),
                CalendarDuration::Weeks(_) => at.add_days(dir * row),
            };
            let to = match event.key {
                Key::Left => at.add_days(-1),
                Key::Right => at.add_days(1),
                Key::Up => at.add_days(-row),
                Key::Down => at.add_days(row),
                Key::PageUp => page_key(-1),
                Key::PageDown => page_key(1),
                Key::Home => first,
                Key::End => last,
                Key::Enter | Key::Space => { pick(cx.nested(), at); event.stop_propagation(); return; }
                _ => return,
            };
            let to = bounded_day(to);
            if to == at || blocked_end(cx, to) {
                event.stop_propagation();
                return;
            }
            if day_view && matches!(event.key, Key::Up | Key::Down | Key::PageUp | Key::PageDown) {
                let target = cx[short_page].shift(if to < at { -1 } else { 1 });
                if to >= target.first && to <= target.last() { cx[short_page] = target; }
            }
            if duration == CalendarDuration::Month && matches!(event.key, Key::PageUp | Key::PageDown) {
                let sign = if to < at { -1 } else { 1 };
                if can_step(cx, to > at) {
                    let month = if event.modifiers.shift { system.add_years(cx[month], sign) }
                        else { system.add_months(cx[month], sign * month_count) };
                    cx[showing] = bounded_month(month);
                }
            }
            move_day(cx, to);
            event.stop_propagation();
        });
    for offset in 0..month_count {
        let panel_month = move |cx: &Ctx<'b>| system.add_months(cx[month], offset);
        let shown_weeks = cx.derive(move |cx| {
            if *duration.get(cx) == CalendarDuration::Month {
                let month = panel_month(cx);
                weeks(month, system.add_months(month, 1), first_weekday).into_iter().map(|week| week.to_vec()).collect()
            } else { cx[short_page].grid() }
        });
        // Weekday names over the weeks.
        let mut names = crate::rx::row().role(Role::Row);
        for d in 0..7 {
            let weekday = (first_weekday + d) % 7;
            // A day of that weekday (2024-01-01 was a Monday).
            let sample = Date::new(2024, 1, 1).map_or(start, |m| m.add_days(weekday as i32));
            let weekday = crate::intl::date_part(sample, DatePart::Weekday);
            let narrow = if weekday.chars().count() > 4 { crate::intl::narrow_weekday(sample) } else { None };
            let name = crate::strings::KitMessage::Formatted(weekday);
            let short = narrow.map(crate::strings::KitMessage::Formatted).unwrap_or_else(|| name.clone());
            names = names.child(div().role(Role::ColumnHeader).h_8().flex_row().items_center().justify_center().text_xs().text_color(colors.muted_foreground)
                .aria_label(name).child(crate::rx::label(short)).flex_1());
        }
        // A row per week by position: its cells stay as the month turns, each
        // following the day it shows, so a focused cell keeps focus. A week of
        // another length is another row: its cells are as many as its days.
        let days = crate::rx::for_each(move |cx| cx[shown_weeks].iter().enumerate().map(|(i, row)| (i, row.len())).collect::<Vec<_>>()).key(|week| *week).row(move |w| {
            let (week, columns) = w.cx[w.item];
            let mut row = crate::rx::row().role(Role::Row);
            for d in 0..columns {
                let at = w.cx.reader(move |cx| {
                    let date = cx[shown_weeks].get(week)?.get(d).copied()?;
                    if month_count > 1 && *duration.get(cx) == CalendarDuration::Month
                        && system.first_of_month(date) != system.add_months(cx[month], offset) { return None; }
                    Some(date)
                });
                let outside = w.cx.reader(move |cx| *duration.get(cx) == CalendarDuration::Month && at(cx).is_none_or(|x| system.first_of_month(x) != system.add_months(cx[month], offset)));
                let blocked = w.cx.reader(move |cx| disabled.holds(cx) || at(cx).is_none_or(|x| {
                    !contains(x) || cx[value].pending_start().zip(unavailable_end.as_ref()).is_some_and(|(start, off)| off(start, x))
                }));
                let unavailable = w.cx.reader(move |cx| at(cx).is_some_and(|day| !available(&cx[value], day)));
                let picked = w.cx.reader(move |cx| at(cx).is_some_and(|x| cx[value].picked(x)));
                let between = w.cx.reader(move |cx| at(cx).is_some_and(|x| cx[value].between(x)));
                let selected = w.cx.reader(move |cx| picked(cx) || between(cx));
                let invalid = w.cx.reader(move |cx| error.is_some() && selected(cx));
                let me = w.cx.node_ref();
                // The cursor's cell takes focus while the grid has it.
                w.cx.effect(move |cx| cx[grid_focused] && at(cx) == Some(cx[active_day]), move |cx, mine| {
                    if mine && crate::events::focus_is_visible() && let Some(el) = cx[me] && !el.is_focused() { el.focus(); }
                });
                let cell = div().size_9().rounded_md().flex_row().items_center().justify_center().text_sm()
                    .role(Role::Button).node_ref(me).focusable()
                    .tab_stop(move |cx| at(cx) == Some(cx[active_day]))
                    // Assistive technology can move focus straight to a day
                    // without first sending arrow keys to the grid.
                    .on(crate::rx::Focus, move |cx, &focused| {
                        if focused && !blocked(cx) && let Some(day) = at(cx) && day != cx[active_day] {
                            // Direct keyboard focus on a neighboring month's
                            // day must follow it into that month. Pointer focus
                            // waits for the click before moving the grid.
                            if crate::events::focus_is_visible() { crate::rx::enter(cx, this, move |cx| move_day(cx, day)); }
                            else { cx[cursor] = day; }
                        }
                    })
                    // A press on a neighboring month's day that never became a
                    // click leaves focus there. The grid's keys start from the
                    // focused day, so bring the grid to it first.
                    .on(crate::rx::KeyDown, move |cx, event| {
                        use crate::events::Key;
                        if !matches!(event.key, Key::Left | Key::Right | Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End | Key::Enter | Key::Space) { return; }
                        if !blocked(cx) && let Some(day) = at(cx) && day != cx[active_day] {
                            crate::rx::enter(cx, this, move |cx| move_day(cx, day));
                        }
                    })
                    .aria_label_with(move |cx| {
                        let date = at(cx).map(|x| system.format_date(x, crate::intl::DateStyle::Full)).unwrap_or_default();
                        if at(cx) == Some(cx[today]) { crate::strings::KitMessage::TodayDate(date) } else { crate::strings::KitMessage::Formatted(date) }
                    })
                    .aria_current(crate::a11y::CurrentKind::Date, move |cx| at(cx) == Some(cx[today]))
                    .aria_description_with(move |cx| error.filter(|_| invalid(cx)).cloned().unwrap_or_else(|| crate::rx::Text::data("")))
                    .state(State::Invalid, invalid)
                    .state(State::Disabled, blocked)
                    .style_with(move |cx, s| {
                        if at(cx).is_none() { return s.hidden(); }
                        let s = if blocked(cx) || unavailable(cx) { s.opacity(0.4) } else { s.cursor_pointer() };
                        let s = if outside(cx) { s.text_color(colors.muted_foreground) } else { s };
                        // Today is bold and ringed: a fill would read as picked.
                        let s = if at(cx) == Some(cx[today]) && !picked(cx) { s.font_bold().border_1().border_color(crate::style::Sides::ALL, colors.border) } else { s };
                        if picked(cx) { s.bg(colors.primary).text_color(colors.primary_foreground) }
                        else if between(cx) { s.bg(colors.accent) }
                        else { s }
                    })
                    .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
                    .when(State::Hover, move |s| s.bg(colors.accent))
                    .on(crate::rx::Click, move |cx, _| if let Some(x) = at(cx) { pick(cx.nested(), x) })
                    .child(crate::rx::text(move |cx| crate::rx::Text::data(at(cx).map(|x| crate::intl::number(i64::from(month_index(x) + 1))).unwrap_or_default())));
                row = row.child(div().role(Role::GridCell).state(State::Selected, selected)
                    .state(State::Disabled, move |cx| blocked(cx) || unavailable(cx))
                    .flex_row().justify_center().child(cell).flex_1());
            }
            row.into()
        });
        let day_grid = crate::rx::column().role(Role::Grid)
            .aria_label_with(move |cx| {
                let period: crate::rx::Text = if *duration.get(cx) == CalendarDuration::Month {
                    crate::strings::KitMessage::Formatted(system.format_part(panel_month(cx), DatePart::MonthYear)).into()
                } else { day_range(cx[short_page], true) };
                if let Some(name) = grid_name {
                    let name = name.translated().unwrap_or_else(|| name.clone());
                    crate::strings::KitMessage::CalendarGridName(name.into_words(), period.into_words()).into()
                } else { period }
            })
            .aria_structure_with(move |cx| {
                let duration = *duration.get(cx);
                if duration == CalendarDuration::Month { return crate::a11y::Structure::default(); }
                crate::a11y::Structure {
                    row_count: Some(cx[shown_weeks].len()),
                    col_count: Some(duration.columns() as usize),
                    ..Default::default()
                }
            })
            .child(names.style_with(move |cx, s| if *duration.get(cx) == CalendarDuration::Month { s } else { s.hidden() }))
            .child(days);
        let day_grid = if V::MULTIPLE { day_grid.aria_multiselectable() } else { day_grid };
        let mut panel = crate::rx::column().w(crate::style::px(256.0)).max_w_full();
        if month_count > 1 {
            panel = panel.child(div().role(Role::Heading(2)).text_center().text_sm().font_medium()
                .style_with(move |cx, s| if *duration.get(cx) == CalendarDuration::Month { s } else { s.hidden() })
                .child(crate::rx::text(move |cx| crate::strings::KitMessage::Formatted(system.format_part(panel_month(cx), DatePart::MonthYear)))));
        }
        panel = panel.child(day_grid);
        if offset > 0 {
            panel = panel.style_with(move |cx, s| if *duration.get(cx) == CalendarDuration::Month { s } else { s.hidden() });
        }
        day_grids = day_grids.child(panel);
    }
    // The month view: the year's months, three across.
    let month_rows = crate::rx::for_each(move |cx| {
        let count = system.months_in_year(cx[month]);
        (0..count).step_by(3).map(|start| (start, (count - start).min(3))).collect::<Vec<_>>()
    }).row(move |w| {
        let (start, count) = w.cx[w.item];
        let mut row = crate::rx::row().gap_1();
        for offset in start..start + count {
            let date = w.cx.reader(move |cx| system.add_months(system.first_of_year(cx[month]), i32::from(offset)));
            let month_disabled = w.cx.reader(move |cx| disabled.holds(cx) || !(first_month..=last_month).contains(&date(cx)));
            let selected = w.cx.reader(move |cx| cx[month] == date(cx));
            row = row.child(div().h_9().rounded_md().flex_row().items_center().justify_center().text_sm().role(Role::Button).focusable().cursor_pointer()
                .disabled(month_disabled)
                .when(State::Hover, move |s| s.bg(colors.accent))
                .state(State::Selected, selected)
                .aria_current(crate::a11y::CurrentKind::Item, selected)
                .style_with(move |cx, s| if month_disabled(cx) { s.opacity(0.4) }
                    else if selected(cx) { s.bg(colors.primary).text_color(colors.primary_foreground) } else { s })
                .on(crate::rx::Click, move |cx, _| {
                    if month_disabled(cx) { return; }
                    let to = date(cx);
                    crate::rx::enter(cx, this, move |cx| { cx[showing] = to; cx[view] = CalendarView::Day; });
                })
                .child(crate::rx::text(move |cx| crate::strings::KitMessage::Formatted(system.format_part(date(cx), DatePart::Month { short: true })))).flex_1());
        }
        row.into()
    });
    let months = crate::rx::column().gap_1().child(month_rows);
    // The year view: a page of years, five across.
    let mut year_rows = crate::rx::column().gap_1();
    for r in 0..4 {
        let mut row = crate::rx::row().gap_1();
        for c in 0..5 {
            let year = move |cx: &Ctx<'b>| cx[page] + r * 5 + c;
            let shown = move |cx: &Ctx<'b>| year(cx) >= years.0 && year(cx) <= years.1;
            row = row.child(div().h_9().rounded_md().flex_row().items_center().justify_center().text_sm().role(Role::Button).focusable().cursor_pointer()
                .inert(move |cx| !shown(cx))
                .disabled(move |cx| disabled.holds(cx))
                .when(State::Hover, move |s| s.bg(colors.accent))
                .state(State::Selected, move |cx| system.year(cx[month]) == year(cx))
                .style_with(move |cx, s| {
                    let s = if shown(cx) { s } else { s.invisible() };
                    if system.year(cx[month]) == year(cx) { s.bg(colors.primary).text_color(colors.primary_foreground) } else { s }
                })
                .on(crate::rx::Click, move |cx, _| {
                    if disabled.holds(cx) || !shown(cx) { return; }
                    let shift = year(cx) - system.year(cx[month]);
                    cx[showing] = bounded_month(system.add_years(cx[month], shift));
                    cx[view] = CalendarView::Month;
                })
                .child(crate::rx::text(move |cx| crate::rx::Text::data(alloc::format!("{}", year(cx))))).flex_1());
        }
        year_rows = year_rows.child(row);
    }
    let shows = move |which: CalendarView| move |cx: &Ctx<'b>, s: crate::style::StyleRefinement| if cx[view] == which { s } else { s.hidden() };
    let width = 24.0 + 256.0 * month_count as f32 + 8.0 * (month_count - 1) as f32;
    let mut root = crate::rx::column().role(Role::Application).gap_2().p_3().max_w_full()
        .style_with(move |cx, s| {
            if s.width.is_some() { return s; }
            crate::rx::env::track(cx, crate::rx::env::Env::Window);
            let ideal = if *duration.get(cx) == CalendarDuration::Month { width } else { 280.0 };
            let available = crate::graph::window_size().x;
            // An auto-sized parent can grow with the calendar. Constrain
            // the page to the window too, so the month grids wrap.
            s.w(crate::style::px(if available > 0.0 { ideal.min(available) } else { ideal }))
        })
        .child(header)
        .child(day_grids.style_with(shows(CalendarView::Day)))
        .child(months.style_with(shows(CalendarView::Month)))
        .child(year_rows.style_with(shows(CalendarView::Year)));
    if custom {
        root = root.child(div().role(Role::Status).live().visually_hidden()
            .child(crate::rx::text(move |cx| crate::strings::KitMessage::Formatted(visible_range(cx, true))))
            .style_with(move |cx, s| {
                if cx[view] == CalendarView::Day && *duration.get(cx) == CalendarDuration::Month { s } else { s.hidden() }
            }));
    }
    let has_name = name.is_some();
    root = root.aria_label(name.unwrap_or_else(|| crate::rx::Text::from(crate::strings::KitMessage::Calendar)));
    if let Some(source) = label_source {
        root = if has_name { root.aria_labelled_by_ref_with_own(source) } else { root.aria_labelled_by_ref(source) };
    }
    if let Some(description) = description { root = root.aria_description(description); }
    if let Some(source) = description_source { root = root.aria_described_by_ref(source); }
    if let Some(source) = details_source { root = root.aria_details_ref(source); }
    root = caps.apply(root);
    root.id = id;
    root
}


type DatePickerEditor<'b, V> = fn(&mut Ui<'b>, Bound<'b, V>, DatePickerEditing<'b>) -> crate::rx::Element<'b>;

/// A field that opens a [`Calendar`], after the kit's `DatePicker`: it
/// shows the date picked (or a placeholder), and its calendar closes once
/// the value is whole (a day, or a range's end).
pub struct DatePicker<'b, V: DateValue> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, V>,
    placeholder: crate::rx::Text,
    disabled_dates: Option<Box<dyn Fn(Date) -> bool + 'b>>,
    years: (i32, i32),
    month: Option<Date>,
    open: Option<Binding<'b, bool>>,
    close_on_select: bool,
    name: Option<crate::rx::Text>,
    editor: Option<DatePickerEditor<'b, V>>,
    time: TimeEditing,
    disabled: Option<super::Prop<'b, bool>>,
    required: bool,
    invalid: Option<super::Prop<'b, bool>>,
    error: Option<super::Rule<'b, Option<crate::rx::Text>>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V: DateValue> Styled for DatePicker<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: DateValue> DatePicker<'b, V> {
    /// A field over `value`, such as a date, a date range or a [`DateTimeRange`].
    pub fn new(value: impl IntoBinding<'b, V>) -> Self {
        DatePicker { caps: Default::default(), value: value.into_binding(), placeholder: crate::rx::Text::from(crate::strings::KitMessage::PickDate), disabled_dates: None, years: (1900, 2100), month: None, open: None, close_on_select: true, name: None, editor: None, time: TimeEditing::default(), disabled: None, required: false, invalid: None, error: None, id: None, style: StyleRefinement::default() }
    }
    /// What the field shows while no date is picked.
    pub fn placeholder(mut self, text: impl Into<crate::rx::Text>) -> Self { self.placeholder = text.into(); self }
    /// Days its calendar rules out ([`Calendar::disabled_dates`]).
    pub fn disabled_dates(mut self, f: impl Fn(Date) -> bool + 'b) -> Self { self.disabled_dates = Some(Box::new(f)); self }
    /// The years its calendar reaches.
    pub fn years(mut self, first: i32, last: i32) -> Self { self.years = (first.min(last), first.max(last)); self }
    /// The month its calendar opens on when nothing is picked.
    pub fn month(mut self, any_day: Date) -> Self { self.month = Some(any_day); self }
    /// Whether its calendar is open, kept where the app says.
    pub fn open(mut self, open: impl IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
    /// Whether a complete selection closes the calendar. It closes by default.
    pub fn close_on_select(mut self, close: bool) -> Self { self.close_on_select = close; self }
    /// Require a completed date or range. A native form blocks submission until it is present.
    pub fn required(mut self) -> Self { self.required = true; self }
    /// Control the invalid state presented to the user.
    pub fn invalid(mut self, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.invalid = Some(super::Prop::Rule(Box::new(rule)));
        self
    }
    /// Supply an error message for an invalid value.
    pub fn error(mut self, message: impl Fn(&Ctx<'b>) -> Option<crate::rx::Text> + 'b) -> Self {
        self.error = Some(Box::new(message));
        self
    }
}

impl DatePicker<'_, Option<Date>> {
    /// Include editable date segments next to the calendar button.
    pub fn editable(mut self) -> Self {
        self.editor = Some(|cx, value, options| super::date_field::date_segments(cx, options.segments(value, None)));
        self
    }
}

impl DatePicker<'_, Option<DateRange>> {
    /// Include editable start and end date segments next to the calendar button.
    pub fn editable(mut self) -> Self {
        self.editor = Some(range_editor);
        self
    }
}

impl DatePicker<'_, DateTimeRange> {
    /// Include editable date and time segments for each endpoint.
    pub fn editable(mut self) -> Self {
        self.editor = Some(date_time_range_editor);
        self
    }

    /// Whether the editable time shows seconds as well as hours and minutes.
    pub fn time_precision(mut self, precision: TimePrecision) -> Self {
        self.time.precision = precision;
        self
    }

    /// Override the region's hour cycle for the editable time.
    pub fn hour_cycle(mut self, cycle: HourCycle) -> Self {
        self.time.cycle = Some(cycle);
        self
    }

    /// Fill unset times with this time when the calendar closes after selecting both dates.
    /// The default is midnight.
    pub fn placeholder_time(mut self, time: Time) -> Self {
        self.time.placeholder = time;
        self
    }
}

#[derive(Clone, Copy, Default)]
struct TimeEditing {
    precision: TimePrecision,
    cycle: Option<HourCycle>,
    placeholder: Time,
}

#[derive(Clone, Copy)]
struct DatePickerEditing<'b> {
    required: bool,
    disabled: super::Flag<'b>,
    invalid: &'b dyn Fn(&Ctx<'b>) -> bool,
    error_ref: crate::rx::Input<'b, Option<crate::view::ElementRef>>,
    time: TimeEditing,
}

impl<'b> DatePickerEditing<'b> {
    fn segments(self, value: Bound<'b, Option<Date>>, name: Option<crate::rx::Text>) -> super::date_field::DateSegments<'b> {
        super::date_field::DateSegments { value, name, required: self.required, disabled: self.disabled,
            read_only: super::Flag::constant(false), invalid: self.invalid, error_ref: self.error_ref }
    }
}

fn range_editor<'b>(cx: &mut Ui<'b>, value: Bound<'b, Option<DateRange>>, options: DatePickerEditing<'b>) -> crate::rx::Element<'b> {
    let (start, end) = range_field_values(cx, value);
    let start = super::date_field::date_segments(cx, options.segments(start, Some(crate::strings::KitMessage::StartDate.into())));
    let end = super::date_field::date_segments(cx, options.segments(end, Some(crate::strings::KitMessage::EndDate.into())));
    range_endpoints(start, end)
}

fn range_endpoints<'b>(start: crate::rx::Element<'b>, end: crate::rx::Element<'b>) -> crate::rx::Element<'b> {
    crate::rx::row().flex_wrap().items_center().gap_1().child(start)
        .child(div().role(Role::Presentation).child(crate::rx::label(crate::rx::Text::data("–"))))
        .child(end)
}

fn range_field_values<'b>(cx: &mut Ui<'b>, value: Bound<'b, Option<DateRange>>) -> (Bound<'b, Option<Date>>, Bound<'b, Option<Date>>) {
    let initial = cx[value];
    let start = cx.input(initial.map(|range| range.start));
    let end = cx.input(initial.and_then(|range| range.end));
    let published: &'b _ = cx.alloc(core::cell::Cell::new(initial));
    cx.effect(move |cx| cx[value], move |cx, range| {
        if published.replace(range) != range {
            cx[start] = range.map(|range| range.start);
            cx[end] = range.and_then(|range| range.end);
        }
    });
    cx.effect(move |cx| (cx[start], cx[end]), move |cx, (start, end)| {
        let range = start.map(|start| DateRange { start, end: end.filter(|&end| end >= start) });
        published.set(range);
        if cx[value] != range { cx[value] = range; }
    });
    (cx.alloc(start), cx.alloc(end))
}

fn date_time_range_editor<'b>(cx: &mut Ui<'b>, value: Bound<'b, DateTimeRange>, options: DatePickerEditing<'b>) -> crate::rx::Element<'b> {
    use crate::strings::KitMessage;
    let dates = cx.place(Binding::split(move |cx| cx[value].dates, move |cx, next| cx[value].dates = next));
    let (start, end) = range_field_values(cx, dates);
    let start_time = Binding::split(move |cx| cx[value].start_time, move |cx, next| cx[value].start_time = next);
    let end_time = Binding::split(move |cx| cx[value].end_time, move |cx, next| cx[value].end_time = next);
    let cycle = options.time.cycle.unwrap_or_else(HourCycle::regional);
    let endpoint = |cx: &mut Ui<'b>, date, date_name: KitMessage, time, time_name: KitMessage| {
        let date = super::date_field::date_segments(cx, options.segments(date, Some(date_name.into())));
        let time = TimeField::new(time).label(time_name).precision(options.time.precision).hour_cycle(cycle)
            .disabled(move |cx| options.disabled.holds(cx)).picker_error(options.invalid, options.error_ref);
        let time = if options.required { time.required() } else { time };
        crate::rx::row().flex_wrap().items_center().gap_1().child(date).child(time)
    };
    let start = endpoint(cx, start, KitMessage::StartDate, start_time, KitMessage::StartTime);
    let end = endpoint(cx, end, KitMessage::EndDate, end_time, KitMessage::EndTime);
    range_endpoints(start, end)
}

capabilities!([V: DateValue] DatePicker<V>, caps => Focusable);

impl<'b, V: DateValue> crate::rx::Component<'b> for DatePicker<'b, V> {
    fn view(mut self, cx: &mut Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let style = core::mem::take(&mut self.style);
        super::restyle(self.build(cx), style)
    }
}

impl<'b, V: DateValue> DatePicker<'b, V> {
    // Both the standalone trigger and the validation group take the
    // caller's style on their outermost element.
    fn build(self, cx: &mut Ui<'b>) -> View<'b> {
        let DatePicker { caps, value, placeholder, disabled_dates, years, month, open, close_on_select,
            name, editor, time, disabled, required, invalid, error, id, style: _ } = self;
        use crate::strings::KitMessage;
        let value: Bound<'b, V> = cx.place(value);
        let open: Bound<'b, bool> = cx.place(open.unwrap_or_else(|| Binding::own(false)));
        if V::HAS_TIME {
            let initially_open = cx[open];
            let was_open = cx.alloc(core::cell::Cell::new(initially_open));
            cx.effect(move |cx| cx[open], move |cx, open| if was_open.replace(open) && !open {
                let mut next = cx[value].clone();
                next.finish_times(time.placeholder);
                if cx[value] != next { cx[value] = next; }
            });
        }
        let off: Option<&'b dyn Fn(Date) -> bool> = match disabled_dates { Some(f) => Some(&**cx.alloc(f)), None => None };
        let grouped = name.is_some() || editor.is_some() || required || error.is_some() || invalid.is_some() || disabled.is_some();
        let disabled = cx.disabled_flag(disabled);
        cx.effect(move |cx| disabled.holds(cx) && cx[open], move |cx, close| if close { cx[open] = false; });
        let shown = placeholder.clone();
        let mut trigger = if editor.is_some() {
            super::Button::icon_only(crate::components::IconName::Calendar, KitMessage::OpenCalendar).outline()
        } else {
            super::Button::new(placeholder).outline().icon(crate::components::IconName::Calendar)
                .label_with(move |cx| match cx[value].written() { Some(w) => KitMessage::Formatted(w).into(), None => shown.clone() })
        };
        trigger = super::Disable::disabled(caps.forward(trigger), move |cx| disabled.holds(cx));
        *super::Control::id_slot(&mut trigger) = id;
        let picker = super::Popover::new().open(open).trigger(trigger).content(move |_| {
            let mut calendar = Calendar::new(crate::rx::Outer(value)).years(years.0, years.1);
            if close_on_select { calendar = calendar.on_select(move |cx, _| cx[open] = false); }
            if let Some(m) = month { calendar = calendar.month(m); }
            if let Some(f) = off { calendar = calendar.disabled_dates(f); }
            calendar.into()
        });
        if !grouped { return View::from(picker); }

        let form = super::forms::form_here();
        let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
        let shows = super::forms::shows_now(form, native);
        let focused = cx.input(false);
        let was_invalid = cx.input(false);
        let controlled = invalid.map(|rule| cx.val(rule));
        let error = &*cx.alloc(error);
        let needs_date = move |cx: &Ctx<'b>| required && !cx[value].ready_to_submit() && !disabled.holds(cx);
        let (saves, saved) = (super::forms::saves_in(form), cx.alloc(core::cell::Cell::new(0)));
        cx.effect(move |cx| (shows(cx), needs_date(cx), cx[focused], saves(cx)), move |cx, (attempted, missing, editing, saves)| {
            let kept = saved.replace(saves) == saves && editing && cx[was_invalid];
            let invalid = (attempted && missing) || kept;
            if cx[was_invalid] != invalid { cx[was_invalid] = invalid; }
        });
        let error_text = move |cx: &Ctx<'b>| {
            let message = error.as_ref().and_then(|f| f(cx));
            if !controlled.map_or(message.is_some() || cx[was_invalid], |rule| *rule.get(cx)) { return None; }
            message.or_else(|| Some(if V::MULTIPLE { KitMessage::DateRangeRequired } else { KitMessage::DateRequired }.into()))
        };
        let wrong = move |cx: &Ctx<'b>| error_text(cx).is_some();
        let error_ref = cx.node_ref();
        let mut group = crate::rx::row().flex_wrap().gap_1().items_center().role(Role::Group)
            .aria_label(name.unwrap_or_else(|| KitMessage::PickDate.into()))
            .aria_described_by_ref(error_ref)
            .state(State::Disabled, move |cx| disabled.holds(cx))
            .state(State::Required, move |_| required)
            .state(State::Invalid, wrong);
        if let Some(editor) = editor {
            let options = DatePickerEditing { required, disabled, invalid: &*cx.alloc(wrong), error_ref, time };
            group = group.child(editor(cx, value, options).on(crate::rx::FocusWithin, move |cx, &on| cx[focused] = on));
        }
        let mut root = crate::rx::column().gap_1();
        if V::HAS_TIME && editor.is_some() { root = root.w_full(); }
        if native {
            root = root.blocks_submit().state(State::Invalid, move |cx| shows(cx) && (needs_date(cx) || wrong(cx)));
        }
        root.child(group.child(picker)).child(super::error_row(cx, error_text, Some(error_ref))).into()
    }
}


controls! {
    { [V: DateValue] Calendar<V> => value(V): value; id: id; label: name; description: description }
    { [V: DateValue] DatePicker<V> => value(V): value; id: id; label: name; disabled: disabled }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u8, d: u8) -> Date { Date::new(y, m, d).unwrap() }

    /// GPUI's `test_days` and `six_week_month_is_not_truncated`: August
    /// 2025 starts on a Friday and needs six Sunday-first weeks.
    #[test]
    fn a_month_shows_its_weeks_from_the_first_weekday() {
        let rows = weeks(day(2025, 8, 1), day(2025, 9, 1), 6);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0][0], day(2025, 7, 27), "the Sunday before");
        assert_eq!(rows[5][0], day(2025, 8, 31));
        let rows = weeks(day(2026, 2, 1), day(2026, 3, 1), 6);
        assert_eq!(rows.len(), 6, "February 2026 fills four weeks exactly, and still shows six");
        let monday = weeks(day(2026, 12, 1), day(2027, 1, 1), 0);
        assert_eq!(monday[0][0], day(2026, 11, 30), "a Monday");
    }

    /// GPUI's `range_selection_restarts_and_completes`.
    #[test]
    fn a_range_starts_completes_and_starts_again() {
        let (a, b) = (day(2025, 2, 10), day(2025, 2, 12));
        let mut range: Option<DateRange> = None;
        range.pick(a);
        assert!(!range.complete());
        range.pick(b);
        assert_eq!(range, Some(DateRange { start: a, end: Some(b) }));
        assert!(range.between(day(2025, 2, 11)) && !range.between(b));
        range.pick(a);
        assert_eq!(range, Some(DateRange { start: a, end: None }), "a pick after a whole range starts again");
        range.pick(day(2025, 2, 1));
        assert_eq!(range, Some(DateRange { start: day(2025, 2, 1), end: None }), "before the start: it starts there");
    }

    /// GPUI's `year_page_navigation_respects_both_bounds`.
    #[test]
    fn year_pages_stay_within_the_years() {
        assert_eq!(year_page(2026, (2000, 2041)), 2020);
        assert_eq!(year_page(1990, (2000, 2041)), 2000);
        assert_eq!(year_page(2041, (2000, 2041)), 2040);
    }
}
