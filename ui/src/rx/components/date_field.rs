use super::{Binding, Bound, Ctx, IntoBinding, Ui, View, div};
use crate::a11y::{Role, State};
use crate::intl::{Date, Language};
use crate::rx::Text;
use crate::strings::KitMessage;
use crate::style::{StyleRefinement, Styled};

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part { Month, Day, Year }

impl Part {
    fn name(self) -> KitMessage {
        match self {
            Self::Month => KitMessage::DateMonth,
            Self::Day => KitMessage::DateDay,
            Self::Year => KitMessage::DateYear,
        }
    }

    fn placeholder(self) -> KitMessage {
        match self {
            Self::Month => KitMessage::DateMonthPlaceholder,
            Self::Day => KitMessage::DateDayPlaceholder,
            Self::Year => KitMessage::DateYearPlaceholder,
        }
    }

    fn max(self, parts: Parts) -> u32 {
        match self {
            Self::Month => 12,
            Self::Day => u32::from(parts.month.filter(|&month| month > 0 && month <= 12)
                .map_or(31, |month| Date::days_in_month(parts.year.unwrap_or(2000) as i32, month as u8))),
            Self::Year => 9999,
        }
    }

    fn digits(self) -> u8 { if self == Self::Year { 4 } else { 2 } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Parts { month: Option<u32>, day: Option<u32>, year: Option<u32> }

impl Parts {
    fn of(date: Option<Date>) -> Self {
        date.map_or_else(Self::default, |date| Self {
            month: Some(u32::from(date.month())),
            day: Some(u32::from(date.day())),
            year: Some(date.year().max(1) as u32),
        })
    }

    fn date(self) -> Option<Date> {
        let year = self.year.filter(|&year| (1..=9999).contains(&year))?;
        Date::new(year as i32, self.month? as u8, self.day? as u8)
    }

    fn get(self, part: Part) -> Option<u32> {
        match part {
            Part::Month => self.month,
            Part::Day => self.day,
            Part::Year => self.year,
        }
    }

    fn with(mut self, part: Part, value: Option<u32>) -> Self {
        match part {
            Part::Month => self.month = value,
            Part::Day => self.day = value,
            Part::Year => self.year = value,
        }
        self
    }
}

#[derive(Clone)]
enum Piece { Part(Part), Literal(String) }

/// Get the segment order and literals from the locale's short date pattern.
/// Changing each date component independently isolates its localized field.
fn pieces(region: &Language) -> Vec<Piece> {
    use icu_datetime::FixedCalendarDateTimeFormatter;
    use icu_datetime::fieldsets::YMD;
    use icu_datetime::input::Date as IcuDate;
    use icu_datetime::options::YearStyle;

    let fallback = || alloc::vec![Piece::Part(Part::Month), Piece::Literal("/".into()),
        Piece::Part(Part::Day), Piece::Literal("/".into()), Piece::Part(Part::Year)];
    let Ok(locale) = icu_locale_core::Locale::try_from_str(&region.tag()) else { return fallback(); };
    let Ok(format) = FixedCalendarDateTimeFormatter::<icu_calendar::Gregorian, _>::try_new(
        (&locale).into(), YMD::short().with_year_style(YearStyle::Full),
    ) else { return fallback(); };
    let written = |year, month, day| format.format(&IcuDate::try_new_gregorian(year, month, day)
        .expect("the date layout uses valid Gregorian dates")).to_string();
    let sample = written(2001, 12, 16);
    let mut ranges = [
        (changed_field(&sample, &written(1998, 12, 16)), Part::Year),
        (changed_field(&sample, &written(2001, 9, 16)), Part::Month),
        (changed_field(&sample, &written(2001, 12, 27)), Part::Day),
    ];
    ranges.sort_by_key(|(field, _)| field.start);
    let mut out = Vec::with_capacity(7);
    let mut end = 0;
    for (field, part) in ranges {
        if field.is_empty() || field.start < end { return fallback(); }
        if end < field.start { out.push(Piece::Literal(sample[end..field.start].into())); }
        end = field.end;
        out.push(Piece::Part(part));
    }
    if end < sample.len() { out.push(Piece::Literal(sample[end..].into())); }
    out
}

fn changed_field(sample: &str, changed: &str) -> core::ops::Range<usize> {
    let start = sample.chars().zip(changed.chars()).take_while(|(a,b)| a == b)
        .map(|(c,_)| c.len_utf8()).sum::<usize>();
    let tail = sample[start..].chars().rev().zip(changed[start..].chars().rev())
        .take_while(|(a,b)| a == b).map(|(c,_)| c.len_utf8()).sum::<usize>();
    start..sample.len() - tail
}

/// The value written and edited by a DateField.
pub trait DateFieldValue: Clone + PartialEq + 'static {
    /// The value's civil date.
    fn civil_date(&self) -> Date;

    /// Replace the civil date, preserving any time and zone in the reference.
    fn with_civil_date(date: Date, reference: Option<&Self>) -> Option<Self>;
}

impl DateFieldValue for Date {
    fn civil_date(&self) -> Date { *self }
    fn with_civil_date(date: Date, _: Option<&Self>) -> Option<Self> { Some(date) }
}

impl DateFieldValue for crate::intl::ZonedDateTime {
    fn civil_date(&self) -> Date { self.date() }
    fn with_civil_date(date: Date, reference: Option<&Self>) -> Option<Self> { reference?.with_date(date) }
}

/// An editable calendar date with separately focusable month, day and year.
/// Incomplete entries keep their text locally and publish no date until all
/// three parts describe a valid date.
pub struct DateField<'b, V: DateFieldValue = Date> {
    value: Binding<'b, Option<V>>,
    reference: Option<V>,
    name: Option<Text>,
    required: bool,
    disabled: Option<super::Prop<'b, bool>>,
    read_only: Option<super::Prop<'b, bool>>,
    invalid: Option<super::Prop<'b, bool>>,
    error: Option<Box<dyn Fn(&Ctx<'b>) -> Option<Text> + 'b>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V: DateFieldValue> Styled for DateField<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> DateField<'b> {
    /// An editable date. An empty value displays placeholders.
    pub fn new(value: impl IntoBinding<'b, Option<Date>>) -> Self {
        Self::field(value.into_binding(), None)
    }
}

impl<'b> DateField<'b, crate::intl::ZonedDateTime> {
    /// Edit the date of a zoned value while keeping its wall-clock time.
    /// An initially empty field uses the reference's time and zone.
    pub fn zoned(
        value: impl IntoBinding<'b, Option<crate::intl::ZonedDateTime>>,
        reference: crate::intl::ZonedDateTime,
    ) -> Self {
        Self::field(value.into_binding(), Some(reference))
    }
}

impl<'b, V: DateFieldValue> DateField<'b, V> {
    fn field(value: Binding<'b, Option<V>>, reference: Option<V>) -> Self {
        Self { value, reference, name: None, required: false, disabled: None, read_only: None,
            invalid: None, error: None, id: None, style: StyleRefinement::default() }
    }

    /// Require a complete date. In a native form, an incomplete value blocks submission.
    pub fn required(mut self) -> Self { self.required = true; self }

    /// Keep the field readable and focusable while preventing edits.
    pub fn read_only_with(mut self, read_only: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.read_only = Some(super::Prop::Rule(Box::new(read_only)));
        self
    }

    /// Control the exposed invalid state, including when native validation checks the date.
    pub fn invalid(mut self, invalid: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.invalid = Some(super::Prop::Rule(Box::new(invalid)));
        self
    }

    /// Supply an error message for an invalid date.
    pub fn error(mut self, error: impl Fn(&Ctx<'b>) -> Option<Text> + 'b) -> Self {
        self.error = Some(Box::new(error));
        self
    }
}

impl<'b, V: DateFieldValue> From<DateField<'b, V>> for View<'b> {
    fn from(mut field: DateField<'b, V>) -> View<'b> {
        let style = core::mem::take(&mut field.style);
        super::restyle(crate::rx::view(move |cx| date_field(cx, field)), style)
    }
}

fn date_field<'b, V: DateFieldValue>(cx: &mut Ui<'b>, field: DateField<'b, V>) -> crate::rx::Element<'b> {
    let DateField { value, reference, name, required, disabled, read_only, invalid, error, id, style: _ } = field;
    let model = cx.place(value);
    let reference = cx.input(reference);
    let value = cx.place(Binding::split(
        move |cx| cx[model].as_ref().map(DateFieldValue::civil_date),
        move |cx, date| {
            // Retain the latest complete time and zone while the user edits
            // a partial date. External replacements take priority.
            if let Some(current) = cx[model].clone() { cx[reference] = Some(current); }
            cx[model] = date.and_then(|date| V::with_civil_date(date, cx[reference].as_ref()));
        },
    ));
    let disabled = cx.disabled_flag(disabled);
    let read_only = cx.read_only_flag(read_only);
    let controlled = invalid.map(|rule| cx.val(rule));
    let error = &*cx.alloc(error);
    let form = super::forms::form_here();
    let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
    let shows = super::forms::shows_now(form, native);
    let focused = cx.input(false);
    let was_invalid = cx.input(false);
    let error_ref = cx.node_ref();
    let needs_date = move |cx: &Ctx<'b>| required && cx[value].is_none() && !disabled.holds(cx) && !read_only.holds(cx);
    cx.effect(move |cx| (shows(cx), needs_date(cx), cx[focused]), move |cx, (attempted, missing, focused)| {
        let next = (attempted && missing) || (focused && cx[was_invalid]);
        if cx[was_invalid] != next { cx[was_invalid] = next; }
    });
    let error_text = move |cx: &Ctx<'b>| {
        let message = error.as_ref().and_then(|f| f(cx));
        if !controlled.map_or(message.is_some() || cx[was_invalid], |rule| *rule.get(cx)) {
            return None;
        }
        message.or_else(|| Some(KitMessage::DateRequired.into()))
    };
    let wrong = move |cx: &Ctx<'b>| error_text(cx).is_some();
    let description = move |cx: &Ctx<'b>| error_text(cx).unwrap_or_default();
    let invalid = &*cx.alloc(wrong);
    let options = DateSegments { value, name: Some(name.unwrap_or_else(|| KitMessage::PickDate.into())),
        required, disabled, read_only, invalid, error_ref };
    let mut group = date_segments(cx, options).on(crate::rx::FocusWithin, move |cx, &on| cx[focused] = on);
    group.id = id;
    let mut root = crate::rx::column().gap_1();
    if native {
        // Form validity can block submission independently of the field's
        // controlled error presentation. The visible group points to its error.
        root = root.blocks_submit()
            .state(State::Invalid, move |cx| shows(cx) && (needs_date(cx) || wrong(cx)));
    }
    root.child(group).child(crate::rx::show(wrong).then(move |_| {
        div().role(Role::Text).live().text_sm().text_color(crate::theme::colors().danger)
            .node_ref(crate::rx::In::within(error_ref))
            .child(crate::rx::text(move |cx| description(crate::rx::outer(cx)))).into()
    }))
}

pub(super) struct DateSegments<'b> {
    pub value: Bound<'b, Option<Date>>,
    pub name: Option<Text>,
    pub required: bool,
    pub disabled: super::Flag<'b>,
    pub read_only: super::Flag<'b>,
    pub invalid: &'b dyn Fn(&Ctx<'b>) -> bool,
    pub error_ref: crate::rx::Input<'b, Option<crate::view::ElementRef>>,
}

pub(super) fn date_segments<'b>(cx: &mut Ui<'b>, segments: DateSegments<'b>) -> crate::rx::Element<'b> {
    let DateSegments { value, name, required, disabled, read_only, invalid, error_ref } = segments;
    let initial = cx[value];
    let parts = cx.input(Parts::of(initial));
    let exported: &'b core::cell::Cell<Option<Date>> = cx.alloc(core::cell::Cell::new(initial));
    cx.effect(move |cx| cx[value], move |cx, date| {
        if exported.replace(date) != date { cx[parts] = Parts::of(date); }
    });
    let update = move |cx: &mut Ctx<'b>, next: Parts| {
        cx[parts] = next;
        let date = next.date();
        exported.set(date);
        if cx[value] != date { cx[value] = date; }
    };
    let region = crate::intl::region();
    let pattern = pieces(&region);
    let refs: Vec<_> = pattern.iter().filter(|piece| matches!(piece, Piece::Part(_))).map(|_| cx.node_ref()).collect();
    let refs: &'b [_] = cx.alloc(refs);
    let focus = move |cx: &Ctx<'b>, at: usize| if let Some(el) = refs.get(at).and_then(|r| cx[*r]) { el.focus(); };
    let held = cx.input(None::<(u32, u8)>);
    let colors = crate::theme::colors();
    let rtl = super::rtl_here();
    let look = super::kit::<crate::looks::TextInput>(&crate::looks::TextInputPart::Field);
    let mut group = crate::rx::row().items_center().gap_0p5().look(&look).role(Role::Group)
        .state(State::Disabled, move |cx| disabled.holds(cx))
        .state(State::ReadOnly, move |cx| read_only.holds(cx))
        .state(State::Required, move |_| required)
        .state(State::Invalid, invalid)
        .aria_described_by_ref(error_ref)
        .when(State::has(State::FocusVisible), move |s| s.outline(2.0, colors.ring))
        .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
        .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, _| if !disabled.holds(cx) { focus(cx, 0) });
    if let Some(name) = name { group = group.aria_label(name); }
    let mut typers: Vec<&'b dyn Fn(&mut Ctx<'b>, char) -> bool> = Vec::new();
    for piece in pattern {
        let part = match piece {
            Piece::Literal(text) => {
                group = group.child(div().role(Role::Presentation).text_color(colors.muted_foreground).child(Text::data(text).element()));
                continue;
            }
            Piece::Part(part) => part,
        };
        let i = typers.len();
        let current = move |cx: &Ctx<'b>| cx[parts].get(part);
        let set = move |cx: &mut Ctx<'b>, v: Option<u32>| {
            let next = cx[parts].with(part, v);
            update(cx, next);
        };
        let can_edit = move |cx: &Ctx<'b>| !disabled.holds(cx) && !read_only.holds(cx);
        let typed = move |cx: &mut Ctx<'b>, ch: char| {
            let Some(digit) = ch.to_digit(10).filter(|_| can_edit(cx)) else { return false; };
            let max = part.max(cx[parts]);
            let next = cx[held].map(|(value, length)| (value * 10 + digit, length + 1));
            let (value, length) = next.filter(|(v, _)| *v <= max).unwrap_or((digit, 1));
            set(cx, Some(value));
            if length == part.digits() || value * 10 > max {
                cx[held] = None;
                focus(cx, i + 1);
            } else { cx[held] = Some((value, length)); }
            true
        };
        typers.push(cx.alloc(typed));
        let number = move |cx: &Ctx<'b>| current(cx).map(|v| Text::data(crate::intl::number(v))).unwrap_or_else(|| part.placeholder().into());
        let segment = div().px_1().rounded_sm().role(Role::SpinButton).aria_label(part.name()).node_ref(refs[i])
            .focusable().tab_stop(move |cx| !disabled.holds(cx))
            .state(State::Disabled, move |cx| disabled.holds(cx))
            .state(State::ReadOnly, move |cx| read_only.holds(cx))
            .state(State::Required, move |_| required)
            .state(State::Invalid, invalid)
            .aria_described_by_ref(error_ref)
            .aria_value_text(number)
            .aria_value(move |cx| current(cx).map(|v| [v as f32, 1.0, part.max(cx[parts]) as f32]))
            .when(State::Focus, move |s| s.bg(colors.accent))
            .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
            .on(crate::rx::Focus, move |cx, _| cx[held] = None)
            .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
                if !disabled.holds(cx) { focus(cx, i); }
                event.stop_propagation();
            })
            .on(crate::rx::KeyDown, move |cx, event| {
                use crate::events::Key;
                if disabled.holds(cx) { return; }
                match event.key {
                    Key::Up | Key::Down if can_edit(cx) => {
                        let max = part.max(cx[parts]);
                        let up = event.key == Key::Up;
                        let next = match (current(cx), up) {
                            (Some(v), true) if v < max => v + 1,
                            (Some(v), false) if v > 1 => v - 1,
                            (_, true) => 1,
                            (_, false) => max,
                        };
                        set(cx, Some(next));
                        cx[held] = None;
                    }
                    Key::Left | Key::Right => {
                        let forward = (event.key == Key::Right) != rtl;
                        if forward { focus(cx, i + 1); }
                        else if i > 0 { focus(cx, i - 1); }
                    }
                    Key::Backspace if can_edit(cx) => {
                        if let Some(v) = current(cx) { set(cx, (v >= 10).then_some(v / 10)); }
                        else if i > 0 { focus(cx, i - 1); }
                        cx[held] = None;
                    }
                    Key::Delete if can_edit(cx) => { set(cx, None); cx[held] = None; }
                    Key::Enter => {}
                    Key::Char(c) if typed(cx, c) => {}
                    _ => return,
                }
                event.stop_propagation();
            })
            .child(crate::rx::text(number));
        group = group.child(segment);
    }
    let typers: &'b [_] = cx.alloc(typers);
    group = group.on(crate::rx::Typed, move |cx, text| {
        if disabled.holds(cx) || read_only.holds(cx) { return; }
        for c in text.chars() {
            let Some(at) = refs.iter().position(|r| cx[*r].is_some_and(|el| el.is_focused())) else { break; };
            typers[at](cx, c);
        }
    });
    group
}

controls! {
    { ['b, V: DateFieldValue] DateField<'b, V> => value(Option<V>): value; id: id; disabled: disabled; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gregorian_segment_order_comes_from_the_locale() {
        for (locale, order) in [
            ("en-US", [Part::Month, Part::Day, Part::Year]),
            ("fr-FR", [Part::Day, Part::Month, Part::Year]),
            ("de-DE", [Part::Day, Part::Month, Part::Year]),
            ("ja-JP", [Part::Year, Part::Month, Part::Day]),
            ("ar-EG", [Part::Day, Part::Month, Part::Year]),
            ("th-TH", [Part::Day, Part::Month, Part::Year]),
        ] {
            let region = Language::parse(locale).unwrap();
            let actual = pieces(&region).into_iter().filter_map(|piece| match piece {
                Piece::Part(part) => Some(part),
                Piece::Literal(_) => None,
            }).collect::<Vec<_>>();
            assert_eq!(actual, order, "{locale}");
        }
    }
}
