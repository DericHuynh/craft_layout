use super::{Binding, Bound, ColorChannel, ColorSlider, Ctx, IntoBinding, Labeled, Prop, Ui, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::{Role, State};
use crate::rx::Nested;
use crate::style::{Hsla, Rgba};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// `color` as a hex code: upper case, with its opacity only when it is
/// translucent (`#FF0000`, `#FF00007F`).
pub fn hex_code(color: Rgba) -> String {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut out = alloc::format!("#{:02X}{:02X}{:02X}", channel(color.r), channel(color.g), channel(color.b));
    if color.a < 1.0 { out.push_str(&alloc::format!("{:02X}", (color.a.clamp(0.0, 1.0) * 255.0) as u8)); }
    out
}

/// The palette a picker offers unless the app gives its own.
const PALETTE: [u32; 16] = [
    0x000000, 0x525252, 0xa3a3a3, 0xffffff, 0xef4444, 0xf97316, 0xf59e0b, 0xeab308,
    0x22c55e, 0x14b8a6, 0x06b6d4, 0x3b82f6, 0x6366f1, 0x8b5cf6, 0xd946ef, 0xec4899,
];

/// A color picker.
///
/// A color picked from a palette, set with sliders or typed as a hex code,
/// after the kit's `ColorPicker`.
///
/// A swatch opens a panel: a palette (a press picks a color and closes the
/// panel; hovering previews it on the swatch without picking it), sliders
/// for hue, saturation, lightness and opacity (which change the color as
/// they move and leave the panel open), and a hex field (Enter takes a
/// valid code and closes the panel; leaving the field applies a valid code
/// and keeps the panel open).
pub struct ColorPicker<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, Option<Rgba>>,
    palette: Vec<Rgba>,
    open: Option<Binding<'b, bool>>,
    disabled: Option<Prop<'b, bool>>,
    on_change: Option<Box<dyn Fn(&mut Ui<'b>, Rgba) + 'b>>,
    name: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for ColorPicker<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> ColorPicker<'b> {
    /// A color picker bound to the cell holding the picked color (`None`: none yet).
    pub fn new(value: impl IntoBinding<'b, Option<Rgba>>) -> Self {
        ColorPicker { caps: Default::default(), value: value.into_binding(), palette: PALETTE.iter().map(|&c| crate::style::rgb(c)).collect(), open: None, disabled: None, on_change: None, name: None, id: None, style: StyleRefinement::default() }
    }
    /// The colors its palette offers.
    pub fn palette(mut self, colors: impl IntoIterator<Item = Rgba>) -> Self { self.palette = colors.into_iter().collect(); self }
    /// Whether its panel is open, kept where the app says.
    pub fn open(mut self, open: impl IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
    /// Runs `f` with each color it picks or sets.
    pub fn on_change(mut self, f: impl Fn(&mut Ui<'b>, Rgba) + 'b) -> Self { self.on_change = Some(Box::new(f)); self }
}

capabilities!(ColorPicker, caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for ColorPicker<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let ColorPicker { caps, value, palette, open, disabled, on_change, name, id, style } = self;
        let root = {
            let value: Bound<'b, Option<Rgba>> = cx.place(value);
            let open: Bound<'b, bool> = cx.place(open.unwrap_or_else(|| Binding::own(false)));
            let disabled = cx.disabled_flag(disabled);
            let palette: &'b [Rgba] = cx.alloc(palette);
            let on_change: Option<&'b dyn Fn(&mut Ui<'b>, Rgba)> = match on_change { Some(f) => Some(&**cx.alloc(f)), None => None };
            let this = cx.this();
            // A color hovered in the palette, shown without being picked.
            let preview = cx.input(None::<Rgba>);
            let shown = move |cx: &Ctx<'b>| cx[preview].or(cx[value]);
            let set = crate::rx::callback_with(move |cx, color: Rgba| {
                if cx[value] == Some(color) { return; }
                cx[value] = Some(color);
                if let Some(f) = on_change { crate::rx::enter(cx, this, move |cx| f(cx, color)); }
            });
            // Keep the local hue when the other channels make it invisible.
            let empty = Hsla { h: 0.0, s: 0.0, l: 0.5, a: 1.0 };
            let start = cx[value].map(Hsla::from).unwrap_or(empty);
            let code = cx[value].map(hex_code).unwrap_or_default();
            let (channels, hex) = (cx.input(start), cx.input(code));
            cx.effect(move |cx| (cx[value], cx[open]), move |cx, (color, _)| {
                if color != Some(Rgba::from(cx[channels])) {
                    let next = color.map(Hsla::from).unwrap_or(empty);
                    if cx[channels] != next { cx[channels] = next; }
                }
                let code = color.map(hex_code).unwrap_or_default();
                if cx[hex] != code { cx[hex] = code; }
            });
            let set_channels = crate::rx::callback_with(move |cx, next| {
                if cx[channels] != next {
                    cx[channels] = next;
                    set(cx, Rgba::from(next));
                }
            });
            let commit = crate::rx::callback_with(move |cx, close| {
                if !cx[open] { return; }
                let parsed = Rgba::parse_hex(cx[hex].trim());
                if let Some(color) = parsed { set(cx, color); }
                let code = cx[value].map(hex_code).unwrap_or_default();
                if cx[hex] != code { cx[hex] = code; }
                if close && parsed.is_some() { cx[open] = false; }
            });
            let name = name.unwrap_or_else(|| crate::rx::Text::from(crate::strings::KitMessage::PickColor));
            let colors = crate::theme::colors();
            let swatch = div().size_8().rounded_md().role(Role::Button).aria_label(name.clone()).focusable()
                .disabled(move |cx| disabled.holds(cx)).tab_stop(move |cx| !disabled.holds(cx))
                .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
                .style_with(move |cx, s| if disabled.holds(cx) { s } else { s.cursor_pointer() })
                .aria_value_text(move |cx| crate::rx::Text::data(cx[value].map(hex_code).unwrap_or_default()))
                .on(crate::rx::Click, move |cx, _| if !disabled.holds(cx) { cx[open] = !cx[open]; })
                .place(crate::rx::At::overlay(|at| at));
            let picture = div().size_8().rounded_md().border_1().border_color(crate::style::Sides::ALL, colors.border)
                .pointer_events_none()
                .style_with(move |cx, s| if let Some(color) = shown(cx) { s.bg(color) } else { s })
                .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
                .child(crate::rx::show(move |cx| shown(cx).is_some()).then(move |_| div().size_full().role(Role::Image)
                    .aria_label_with(move |cx| crate::rx::Text::data(cx[preview].or(cx[value]).map(super::color_name).unwrap_or_default())).into()));
            let mut root = div().size_8().child(picture).child(caps.apply_when(swatch, move |cx| !disabled.holds(cx)));
            root.id = id;
            let anchor = cx.node_ref();
            let root = div().node_ref(anchor).child(root).child(crate::rx::show(move |cx| cx[open] && !disabled.holds(cx)).then(move |_| {
                let mut grid = crate::rx::column().gap_1();
                for row_colors in palette.chunks(8) {
                    let mut line = crate::rx::row().gap_1();
                    for &color in row_colors {
                        line = line.child(div().size_6().rounded_sm().bg(color).border_1().border_color(crate::style::Sides::ALL, colors.border)
                            .role(Role::Button).aria_label(crate::rx::Text::data(hex_code(color))).focusable().cursor_pointer()
                            .state(State::Selected, move |cx| cx[value] == Some(color))
                            .when(State::Hover, move |s| s.border_color(crate::style::Sides::ALL, colors.ring))
                            .on(crate::rx::Hover, move |cx, &on| cx[preview] = if on { Some(color) } else { None })
                            .on(crate::rx::Click, move |cx, _| { cx[preview] = None; set(cx.nested(), color); cx[open] = false; }));
                    }
                    grid = grid.child(line);
                }
                let slider = |channel| ColorSlider::new(Binding::split(move |cx| cx[channels], move |cx, next| set_channels(cx.nested(), next)), channel);
                let field = div().on(crate::rx::FocusWithin, move |cx, &inside| {
                    if !inside { commit(cx.nested(), false); }
                }).child(crate::rx::text_input::TextInput::new(hex).label(crate::strings::KitMessage::HexCode)
                    .on_submit(move |cx| commit(cx.nested(), true)));
                crate::rx::portal(crate::rx::column().gap_3().p_3().w(crate::style::px(240.0)).role(Role::Dialog).aria_label(name.clone())
                    .look(&super::kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Popover))
                    .place(crate::rx::At::anchored(anchor, crate::graph::Placement::BottomStart).gap(crate::style::px(4.0)))
                    .on(crate::rx::Dismiss, move |cx, _| { cx[preview] = None; cx[open] = false; })
                    .child(grid)
                    .child(slider(ColorChannel::Hue))
                    .child(slider(ColorChannel::Saturation))
                    .child(slider(ColorChannel::Lightness))
                    .child(slider(ColorChannel::Opacity))
                    .child(field))
            }));
            root
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { ColorPicker => value(Option<Rgba>): value; id: id; label: name; disabled: disabled }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GPUI's `parses_every_supported_hex_width`.
    #[test]
    fn every_hex_width_parses() {
        let white = Rgba::parse_hex("#fff").unwrap();
        assert_eq!(hex_code(white), "#FFFFFF");
        assert_eq!(Rgba::parse_hex("ffffff"), Some(white));
        let half = Rgba::parse_hex("#ff000080").unwrap();
        assert!((half.a - 0.5).abs() < 0.01);
        assert_eq!(Rgba::parse_hex("#f008").map(|c| Hsla::from(c).h), Some(Hsla::from(half).h));
    }

    /// GPUI's `rejects_malformed_hex`.
    #[test]
    fn malformed_hex_does_not_parse() {
        for code in ["#nope", "#12", "#1234567", "", "#+f0000", "#-fffff"] {
            assert_eq!(Rgba::parse_hex(code), None, "{code} should not parse");
        }
    }

    /// GPUI's `formats_alpha_only_when_translucent`.
    #[test]
    fn opacity_is_written_only_when_translucent() {
        assert_eq!(hex_code(Rgba::from(Hsla { h: 0.0, s: 1.0, l: 0.5, a: 1.0 })), "#FF0000");
        assert_eq!(hex_code(Rgba::from(Hsla { h: 0.0, s: 1.0, l: 0.5, a: 0.5 })), "#FF00007F");
    }

    #[test]
    fn hue_saturation_and_lightness_round_trip() {
        for hex in [0xef4444u32, 0x22c55e, 0x3b82f6, 0x777777] {
            let c = crate::style::rgb(hex);
            assert_eq!(hex_code(Rgba::from(Hsla::from(c))), hex_code(c));
        }
    }
}
