use super::{Binding, Bound, Ctx, IntoBinding, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::State;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::segmented_field::{SegmentInput, SegmentedField};

/// A time of day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    /// The hour, 0 to 23.
    pub hour: u8,
    /// The minute, 0 to 59.
    pub minute: u8,
    /// The second, 0 to 59.
    pub second: u8,
}

impl Time {
    /// `hour`:`minute`, when they make a time.
    pub fn new(hour: u8, minute: u8) -> Option<Time> { (hour < 24 && minute < 60).then_some(Time { hour, minute, second: 0 }) }

    pub(super) fn localized(self) -> String {
        use icu_datetime::{NoCalendarFormatter, fieldsets::T, input};
        let language = crate::intl::region();
        if let Ok(locale) = icu_locale_core::Locale::try_from_str(&language.tag())
            && let Ok(formatter) = NoCalendarFormatter::try_new((&locale).into(), T::hms())
            && let Ok(time) = input::Time::try_new(self.hour, self.minute, self.second, 0) {
            return formatter.format(&time).to_string();
        }
        alloc::format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

/// The parts a field shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimePrecision {
    /// Hours and minutes.
    #[default]
    Minute,
    /// Hours, minutes and seconds.
    Second,
}

/// Twelve hours and AM or PM, or twenty-four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HourCycle {
    /// 1 to 12, with AM and PM.
    H12,
    /// 0 to 23.
    #[default]
    H24,
}

impl HourCycle {
    pub(super) fn regional() -> Self {
        use icu_datetime::{DateTimeFormatterPreferences, NoCalendarFormatter, fieldsets::T, input};
        let language = crate::intl::region();
        let Ok(locale) = icu_locale_core::Locale::try_from_str(&language.tag()) else { return Self::default() };
        let Ok(formatter) = NoCalendarFormatter::try_new((&locale).into(), T::hm()) else { return Self::default() };
        let mut preferences: DateTimeFormatterPreferences = (&locale).into();
        preferences.hour_cycle = Some(icu_datetime::preferences::HourCycle::Clock12);
        let Ok(twelve_hour) = NoCalendarFormatter::try_new(preferences, T::hm()) else { return Self::default() };
        let afternoon = input::Time::try_new(13, 37, 0, 0).expect("a valid time");
        if formatter.format(&afternoon).to_string() == twelve_hour.format(&afternoon).to_string() { Self::H12 } else { Self::H24 }
    }
}

/// A part of the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part { Hour, Minute, Second, Period }

impl Part {
    /// Its range as shown (`Period`: 0 for AM, 1 for PM).
    fn range(self, cycle: HourCycle) -> (u8, u8) {
        match (self, cycle) {
            (Part::Hour, HourCycle::H24) => (0, 23),
            (Part::Hour, HourCycle::H12) => (1, 12),
            (Part::Minute | Part::Second, _) => (0, 59),
            (Part::Period, _) => (0, 1),
        }
    }
}

/// `part` of `time` as shown in `cycle`.
pub(crate) fn shown(time: Time, part: Part, cycle: HourCycle) -> u8 {
    match (part, cycle) {
        (Part::Hour, HourCycle::H24) => time.hour,
        (Part::Hour, HourCycle::H12) => if time.hour % 12 == 0 { 12 } else { time.hour % 12 },
        (Part::Minute, _) => time.minute,
        (Part::Second, _) => time.second,
        (Part::Period, _) => (time.hour >= 12) as u8,
    }
}

/// `time` with `part` shown as `value` in `cycle`.
pub(crate) fn with(time: Time, part: Part, value: u8, cycle: HourCycle) -> Time {
    match (part, cycle) {
        (Part::Hour, HourCycle::H24) => Time { hour: value.min(23), ..time },
        (Part::Hour, HourCycle::H12) => Time { hour: value % 12 + if time.hour >= 12 { 12 } else { 0 }, ..time },
        (Part::Minute, _) => Time { minute: value.min(59), ..time },
        (Part::Second, _) => Time { second: value.min(59), ..time },
        (Part::Period, _) => Time { hour: time.hour % 12 + if value == 1 { 12 } else { 0 }, ..time },
    }
}

/// A digit typed into a part already holding `held` digits (`None`: none
/// yet): the value now, and whether the part is full (the next takes
/// focus). A second digit joins the first while the two fit the range.
pub(crate) fn typed(held: Option<u8>, digit: u8, range: (u8, u8)) -> (u8, bool) {
    match held {
        Some(first) if first * 10 + digit <= range.1 => (first * 10 + digit, true),
        _ => {
            let value = digit.max(range.0).min(range.1);
            // Full when no second digit could follow.
            (value, digit * 10 > range.1)
        }
    }
}

/// The locale's two markers and whether they precede the hour.
fn day_periods(region: &crate::intl::Language) -> Option<([String; 2], bool)> {
    use icu_datetime::{DateTimeFormatterPreferences, NoCalendarFormatter, fieldsets::T};
    let locale = icu_locale_core::Locale::try_from_str(&region.tag()).ok()?;
    let mut preferences: DateTimeFormatterPreferences = (&locale).into();
    preferences.hour_cycle = Some(icu_datetime::preferences::HourCycle::Clock12);
    let formatter = NoCalendarFormatter::try_new(preferences, T::hm()).ok()?;
    let example = |hour| {
        let time = icu_datetime::input::Time::try_new(hour, 37, 0, 0).expect("a valid time");
        formatter.format(&time).to_string()
    };
    // Use daytime examples to get the usual morning and afternoon markers
    // in locales that also distinguish periods such as early morning.
    let [am, pm] = [example(9), example(13)];
    let before = [am.trim_end_matches(|c: char| !c.is_alphabetic()), pm.trim_end_matches(|c: char| !c.is_alphabetic())];
    let after = [am.trim_start_matches(|c: char| !c.is_alphabetic()), pm.trim_start_matches(|c: char| !c.is_alphabetic())];
    if before[0] != before[1] && before.iter().all(|s| !s.is_empty() && !s.contains(char::is_numeric)) {
        Some((before.map(str::to_string), true))
    } else if after[0] != after[1] && after.iter().all(|s| !s.is_empty() && !s.contains(char::is_numeric)) {
        Some((after.map(str::to_string), false))
    } else { None }
}

type PickerError<'b> = (&'b dyn Fn(&Ctx<'b>) -> bool, crate::rx::Input<'b, Option<crate::view::ElementRef>>);

/// A time field.
///
/// A time of day typed in parts, after the kit's `TimeField`: the hour,
/// the minute (and the second, at that precision), and in a twelve-hour
/// cycle AM or PM. Each part is a spin button: digits fill it (a second
/// digit when one could follow, else the next part takes focus), Up and
/// Down step it around its range, Left and Right move between parts,
/// Backspace clears it. A press on the field outside its parts focuses the
/// first.
pub struct TimeField<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, Option<Time>>,
    precision: TimePrecision,
    cycle: HourCycle,
    disabled: Option<super::Prop<'b, bool>>,
    read_only: Option<super::Prop<'b, bool>>,
    required: bool,
    error: Option<super::Rule<'b, Option<crate::rx::Text>>>,
    picker_error: Option<PickerError<'b>>,
    name: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for TimeField<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> TimeField<'b> {
    /// A field over `value`, showing hours and minutes on a 24-hour clock;
    /// empty while `None`.
    pub fn new(value: impl IntoBinding<'b, Option<Time>>) -> Self {
        TimeField { caps: Default::default(), value: value.into_binding(), precision: TimePrecision::Minute, cycle: HourCycle::H24, disabled: None, read_only: None, required: false, error: None, picker_error: None, name: None, id: None, style: StyleRefinement::default() }
    }
    /// Read-only while the rule holds: the segments remain navigable.
    pub fn read_only_with(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.read_only = Some(super::Prop::Rule(Box::new(f))); self }
    /// A required time field.
    pub fn required(mut self) -> Self { self.required = true; self }
    /// A validation error, read with each segment and displayed under the field.
    pub fn error(mut self, f: impl Fn(&Ctx<'b>) -> Option<crate::rx::Text> + 'b) -> Self { self.error = Some(Box::new(f)); self }
    pub(super) fn picker_error(mut self, invalid: &'b dyn Fn(&Ctx<'b>) -> bool, error: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.picker_error = Some((invalid, error));
        self
    }
    /// Whether it shows seconds too (minutes by default).
    pub fn precision(mut self, precision: TimePrecision) -> Self { self.precision = precision; self }
    /// A 12-hour clock with AM and PM, or 24 hours (the default).
    pub fn hour_cycle(mut self, cycle: HourCycle) -> Self { self.cycle = cycle; self }
}

capabilities!(TimeField, caps => );

impl<'b> crate::rx::Component<'b> for TimeField<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let TimeField { caps, value, precision, cycle, disabled, read_only, required, error, picker_error, name, id, style } = self;
        let root = {
            let value: Bound<'b, Option<Time>> = cx.place(value);
            let disabled = cx.disabled_flag(disabled);
            let read_only = cx.flag(read_only);
            let error = cx.alloc(error);
            let own_invalid = move |cx: &Ctx<'b>| error.as_ref().is_some_and(|f| f(cx).is_some());
            let invalid = move |cx: &Ctx<'b>| picker_error.is_some_and(|(invalid, _)| invalid(cx)) || own_invalid(cx);
            let description = move |cx: &Ctx<'b>| error.as_ref().and_then(|f| f(cx)).unwrap_or_default();
            let announcement = cx.input(crate::rx::Text::default());
            let mut parts = alloc::vec![Part::Hour, Part::Minute];
            if precision == TimePrecision::Second { parts.push(Part::Second); }
            let periods = if cycle == HourCycle::H12 { day_periods(&crate::intl::region()) } else { None };
            if cycle == HourCycle::H12 {
                if periods.as_ref().is_some_and(|(_, before)| *before) { parts.insert(0, Part::Period); }
                else { parts.push(Part::Period); }
            }
            let markers = periods.map_or_else(|| [
                crate::rx::Text::from(crate::strings::KitMessage::Am),
                crate::rx::Text::from(crate::strings::KitMessage::Pm),
            ], |(markers, _)| markers.map(|text| crate::strings::KitMessage::Formatted(text).into()));
            let markers = &*cx.alloc(markers);
            let parts: &'b [Part] = cx.alloc(parts);
            let segments = SegmentedField::new(cx, parts.len(), disabled, read_only, required);
            // The digit typed into the focused part, waiting for a second.
            let held = cx.input(None::<u8>);
            let colors = crate::theme::colors();
            let mut root = segments.group().state(State::Invalid, invalid).aria_description_with(description);
            if let Some(name) = name { root = root.aria_label(name); }
            if let Some((_, error)) = picker_error { root = root.aria_described_by_ref(error); }
            // What each part does with a character typed into it.
            let mut inputs = Vec::new();
            for (i, &part) in parts.iter().enumerate() {
                if i > 0 && part != Part::Period && parts[i - 1] != Part::Period {
                    root = root.child(div().text_color(colors.muted_foreground).child(crate::rx::label(crate::rx::Text::data(":"))));
                }
                let range = part.range(cycle);
                let current = move |cx: &Ctx<'b>| cx[value].map(|t| shown(t, part, cycle));
                let set = move |cx: &mut Ctx<'b>, v: u8| {
                    let base = cx[value].unwrap_or_default();
                    let next = with(base, part, v, cycle);
                    if cx[value] != Some(next) { cx[value] = Some(next); }
                };
                // A character typed into it: a digit, or a day period's initial.
                let typed_char = move |cx: &mut Ctx<'b>, c: char| -> bool {
                    if !segments.can_edit(cx) { return false; }
                    if part == Part::Period {
                        let period = markers.iter().position(|name| name.chars().find(|c| c.is_alphabetic())
                            .is_some_and(|initial| initial.to_lowercase().eq(c.to_lowercase())));
                        if let Some(period) = period { set(cx, period as u8); return true; }
                        return false;
                    }
                    let Some(c) = super::forms::digit(c) else { return false; };
                    let digit = c as u8 - b'0';
                    let (v, full) = typed(cx[held], digit, range);
                    set(cx, v);
                    // A leading zero displays as 1 in a 12-hour field, but
                    // the next digit must still combine with the typed zero.
                    segments.finish_digit(cx, i, held, (!full).then_some(digit));
                    true
                };
                let backspace = move |cx: &mut Ctx<'b>| { cx[value] = None; cx[held] = None; };
                let displayed = move |cx: &Ctx<'b>| match (part, current(cx)) {
                    (Part::Period, Some(period)) => Some(markers[usize::from(period)].clone()),
                    (_, Some(v)) => Some(crate::rx::Text::data(alloc::format!("{v:02}"))),
                    (_, None) => None,
                };
                inputs.push(SegmentInput {
                    kind: if part == Part::Period { crate::editing::InputKind::Text } else { crate::editing::InputKind::Numeric },
                    text: cx.alloc(move |cx: &Ctx<'b>| displayed(cx).map(crate::rx::Text::into_words).unwrap_or_default()),
                    type_char: cx.alloc(typed_char), backspace: cx.alloc(backspace),
                });
                let name = match part {
                    Part::Hour => crate::strings::KitMessage::Hour,
                    Part::Minute => crate::strings::KitMessage::Minute,
                    Part::Second => crate::strings::KitMessage::Second,
                    Part::Period => crate::strings::KitMessage::Period,
                };
                let spoken = move |cx: &Ctx<'b>| match (part, current(cx)) {
                    (Part::Period, Some(period)) => markers[usize::from(period)].clone(),
                    (_, Some(v)) => crate::rx::Text::data(crate::intl::number(v as u32)),
                    (_, None) => crate::rx::Text::data(""),
                };
                // Watching the value, not focus, prevents an unnecessary
                // live announcement when merely entering the segment.
                cx.effect(current, move |cx, _| if cx[segments.node(i)].is_some_and(|el| el.is_focused()) {
                    cx[announcement] = spoken(cx);
                });
                let mut segment = segments.segment(i, name, held)
                    .state(State::Invalid, invalid).aria_description_with(description)
                    .aria_value_text(spoken)
                    .aria_value(move |cx| current(cx).map(|v| [v as f32, range.0 as f32, range.1 as f32]))
                    .on(crate::rx::KeyDown, move |cx, event| {
                        use crate::events::Key;
                        if segments.disabled(cx) { return; }
                        match event.key {
                            Key::Up | Key::Down | Key::PageUp | Key::PageDown if segments.can_edit(cx) => {
                                let up = matches!(event.key, Key::Up | Key::PageUp);
                                let span = range.1 - range.0 + 1;
                                let next = match current(cx) {
                                    None => if up { range.0 } else { range.1 },
                                    Some(v) => range.0 + ((v - range.0) as i32 + if up { 1 } else { -1 }).rem_euclid(span as i32) as u8,
                                };
                                set(cx, next);
                                cx[held] = None;
                            }
                            Key::Home | Key::End if segments.can_edit(cx) => {
                                set(cx, if event.key == Key::Home { range.0 } else { range.1 });
                                cx[held] = None;
                            }
                            Key::Left | Key::Right => segments.move_horizontal(cx, i, event.key, false),
                            Key::Backspace | Key::Delete if segments.can_edit(cx) => backspace(cx),
                            Key::Char(c) if typed_char(cx, c) => {}
                            _ => return,
                        }
                        event.stop_propagation();
                    })
                    .child(crate::rx::text(move |cx| displayed(cx).unwrap_or_else(|| crate::rx::Text::data("--"))));
                if let Some((_, error)) = picker_error { segment = segment.aria_described_by_ref(error); }
                root = root.child(segment);
            }
            let inputs = &*cx.alloc(inputs);
            root = segments.typed(cx, root, inputs);
            root = root.child(div().live().visually_hidden().child(crate::rx::text(move |cx| cx[announcement].clone())));
            root = caps.apply(root);
            root.id = id;
            div().gap_1().child(root).child(crate::rx::show(own_invalid).then(move |_| div().text_sm().text_color(crate::theme::colors().danger).child(crate::rx::text(move |cx| description(crate::rx::outer(cx)))).into()))
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { TimeField => value(Option<Time>): value; id: id; disabled: disabled; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digit_waits_for_a_second_while_one_could_follow() {
        assert_eq!(typed(None, 1, (0, 23)), (1, false));
        assert_eq!(typed(Some(1), 4, (0, 23)), (14, true));
        assert_eq!(typed(None, 7, (0, 23)), (7, true), "70 is past 23: full");
        assert_eq!(typed(Some(2), 7, (0, 23)), (7, true), "27 is past 23: a fresh 7");
        assert_eq!(typed(None, 0, (1, 12)), (1, false), "clamped into its range");
    }

    #[test]
    fn twelve_hours_show_and_set_with_am_and_pm() {
        let t = Time::new(0, 5).unwrap();
        assert_eq!(shown(t, Part::Hour, HourCycle::H12), 12);
        assert_eq!(shown(t, Part::Period, HourCycle::H12), 0);
        let pm = with(t, Part::Period, 1, HourCycle::H12);
        assert_eq!(pm.hour, 12);
        assert_eq!(with(pm, Part::Hour, 3, HourCycle::H12).hour, 15);
        assert_eq!(with(t, Part::Hour, 12, HourCycle::H12).hour, 0, "12 AM is midnight");
    }
}
