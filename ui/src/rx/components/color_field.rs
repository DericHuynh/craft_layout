use super::{Binding, Changes, Control, Disable, Field, IntoBinding, Labeled, Prop, TextInput, Ui, View, div, hex_code};
use crate::events::Key;
use crate::rx::{Ctx, Text};
use crate::strings::KitMessage;
use crate::style::{Hsla, Rgba, StyleRefinement, Styled};

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::string::String;

/// A channel of an HSL color that can be edited separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorChannel {
    /// Hue, in degrees.
    Hue,
    /// Saturation, from zero to one hundred percent.
    Saturation,
    /// Lightness, from zero to one hundred percent.
    Lightness,
    /// Opacity, from zero to one hundred percent.
    Opacity,
}

impl ColorChannel {
    pub(super) fn name(self) -> KitMessage {
        match self {
            Self::Hue => KitMessage::Hue,
            Self::Saturation => KitMessage::Saturation,
            Self::Lightness => KitMessage::Lightness,
            Self::Opacity => KitMessage::Opacity,
        }
    }

    pub(super) fn get(self, color: Hsla) -> f32 {
        match self {
            Self::Hue => color.h,
            Self::Saturation => color.s * 100.0,
            Self::Lightness => color.l * 100.0,
            Self::Opacity => color.a * 100.0,
        }
    }

    pub(super) fn max(self) -> f32 { if self == Self::Hue { 360.0 } else { 100.0 } }

    pub(super) fn set(self, color: Hsla, value: f32) -> Hsla {
        let value = value.clamp(0.0, self.max());
        match self {
            Self::Hue => Hsla { h: value, ..color },
            Self::Saturation => Hsla { s: value / 100.0, ..color },
            Self::Lightness => Hsla { l: value / 100.0, ..color },
            Self::Opacity => Hsla { a: value / 100.0, ..color },
        }
    }

    fn suffix(self) -> char { if self == Self::Hue { '°' } else { '%' } }

    pub(super) fn display(self, value: f32) -> String {
        let rounded = libm::roundf(value);
        let digits = if (rounded - value).abs() < 0.001 { 0 } else { 2 };
        let number = crate::intl::Quantity::decimal(f64::from(value), digits)
            .map(crate::intl::number).unwrap_or_default();
        alloc::format!("{number}{}", self.suffix())
    }
}

const START: Hsla = Hsla { h: 0.0, s: 1.0, l: 0.5, a: 1.0 };

/// An editable color, in hexadecimal or as a single channel. Enter and blur
/// commit a valid draft, and an invalid draft restores the last color.
pub struct ColorField<'b> {
    value: Binding<'b, Option<Hsla>>,
    channel: Option<ColorChannel>,
    label: Option<Text>,
    disabled: Option<Prop<'b, bool>>,
    read_only: Option<Prop<'b, bool>>,
    invalid: Option<Prop<'b, bool>>,
    required: bool,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> ColorField<'b> {
    /// A hexadecimal color field bound to `value`. `None` displays an empty field.
    pub fn new(value: impl IntoBinding<'b, Option<Hsla>>) -> Self {
        Self { value: value.into_binding(), channel: None, label: None, disabled: None, read_only: None,
            invalid: None, required: false, id: None, style: StyleRefinement::default() }
    }

    /// Edit this channel while leaving the others unchanged.
    pub fn channel(mut self, channel: ColorChannel) -> Self { self.channel = Some(channel); self }
    /// Require a color when the form is submitted.
    pub fn required(mut self) -> Self { self.required = true; self }
    /// Allow focus and copying but prevent editing while `f` holds.
    pub fn read_only_with(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.read_only = Some(Prop::Rule(Box::new(f)));
        self
    }
    /// Expose an app-supplied invalid state.
    pub fn invalid(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.invalid = Some(Prop::Rule(Box::new(f)));
        self
    }
}

impl Styled for ColorField<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Changes<'b> for ColorField<'b> {
    type Value = Option<Hsla>;
    fn value_slot(&mut self) -> &mut Binding<'b, Self::Value> { &mut self.value }
}

impl Labeled for ColorField<'_> {
    fn label_slot(&mut self) -> &mut Option<Text> { &mut self.label }
}

impl<'b> Disable<'b> for ColorField<'b> {
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>> { &mut self.disabled }
}

impl Control for ColorField<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.id }
}

fn hex_channels(color: Hsla) -> (u32, f32) {
    let Rgba { r, g, b, a } = color.into();
    let byte = |v: f32| libm::roundf(v.clamp(0.0, 1.0) * 255.0) as u32;
    ((byte(r) << 16) | (byte(g) << 8) | byte(b), a)
}

fn change_by(color: Option<Hsla>, channel: Option<ColorChannel>, step: f32) -> Hsla {
    match channel {
        Some(channel) => {
            let current = color.unwrap_or(START);
            channel.set(current, if color.is_some() { channel.get(current) + step } else { 0.0 })
        }
        None => {
            let (rgb, a) = color.map(hex_channels).unwrap_or((0, 1.0));
            let rgb = (rgb as i32 + step as i32).clamp(0, 0xFFFFFF) as u32;
            Hsla::from(Rgba { a, ..crate::style::rgb(rgb) })
        }
    }
}

impl<'b> From<ColorField<'b>> for View<'b> {
    fn from(field: ColorField<'b>) -> View<'b> {
        let ColorField { value, channel, label, disabled, read_only, invalid, required, id, style } = field;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let off = cx.disabled_flag(disabled);
            let fixed = cx.read_only_flag(read_only);
            let flagged = cx.invalid_flag(invalid);
            let form = super::forms::form_here();
            let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
            let shows_error = super::forms::shows_now(form, native);
            let missing = move |cx: &Ctx<'b>| required && !off.holds(cx) && !fixed.holds(cx) && cx[value].is_none();
            let display = move |color: Option<Hsla>| color.map(|color| match channel {
                Some(channel) => channel.display(channel.get(color)),
                None => hex_code(Rgba::from(color)),
            }).unwrap_or_default();
            let initial = display(cx[value]);
            let draft = cx.input(initial);
            cx.effect(move |cx| (crate::rx::env::track(cx, crate::rx::env::Env::Region), cx[value]), move |cx, (_, color)| {
                let display = display(color);
                if cx[draft] != display { cx[draft] = display; }
            });
            let put = move |cx: &mut Ui<'b>, color: Option<Hsla>| {
                let previous = cx[value];
                let same = if channel.is_some() { previous == color } else { previous.map(hex_channels) == color.map(hex_channels) };
                if !same { cx[value] = color; }
                let display = display(cx[value]);
                if cx[draft] != display { cx[draft] = display; }
            };
            let commit = move |cx: &mut Ui<'b>| {
                if off.holds(cx) || fixed.holds(cx) { return; }
                let text = cx[draft].trim();
                if text.is_empty() { put(cx, None); return; }
                let parsed = match channel {
                    Some(channel) => {
                        let (decimal, group) = super::forms::number_marks();
                        super::forms::parse_number(text.trim_end_matches(channel.suffix()), decimal, group)
                            .map(|amount| channel.set(cx[value].unwrap_or(START), amount as f32))
                    }
                    None => Rgba::parse_hex(text).map(Hsla::from),
                };
                put(cx, parsed.or(cx[value]));
            };
            let label = label.unwrap_or_else(|| channel.map(ColorChannel::name).unwrap_or(KitMessage::HexCode).into());
            let mut input = TextInput::new(draft).leave_up_down().autocapitalize(None).autocorrect(false).spellcheck(false)
                .disabled(move |cx| off.holds(cx)).read_only_with(move |cx| fixed.holds(cx))
                .invalid(move |cx| flagged.holds(cx) || (shows_error(cx) && missing(cx)))
                .on_submit(move |cx| { commit(cx); if let Some(form) = form { form.submit(cx); } });
            *input.id_slot() = id;
            if channel.is_none() {
                input = input.accept(|value| {
                    let digits = value.strip_prefix('#').unwrap_or(value);
                    digits.len() <= 8 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
                });
            } else { input = input.select_all_on_tab().input_kind(crate::editing::InputKind::Number); }
            let mut field = Field::new(label, input);
            if required {
                field = field.required().error(move |cx| missing(cx).then_some(KitMessage::ColorRequired));
            }
            let mut root = div().on(crate::rx::FocusWithin, move |cx, &inside| if !inside { commit(cx); })
                .on(crate::rx::KeyDown, move |cx, event| {
                    if off.holds(cx) || fixed.holds(cx) || event.modifiers.alt || event.modifiers.control || event.modifiers.platform { return; }
                    let by = match event.key { Key::Up => 1.0, Key::Down => -1.0, _ => return };
                    let next = change_by(cx[value], channel, by);
                    put(cx, Some(next));
                    event.stop_propagation();
                }).child(field);
            root.take_app_style(&style);
            root
        })
    }
}
