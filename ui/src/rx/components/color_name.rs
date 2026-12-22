//! Perceptual color names. The OKLCH name boundaries follow Adobe React
//! Spectrum's color naming, licensed under Apache-2.0.

use crate::style::{Oklch, Rgba};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::string::String;

/// The words from which assistive color names are built. Apps can install
/// their own translation for this message family.
#[crate::messages]
pub enum ColorNameMessage {
    /// The default name of a palette of color swatches.
    #[text("Color swatches")] Palette,
    /// The standalone name for a color at the dark end of the lightness scale.
    #[text("black")] Black,
    /// The standalone name for a color at the light end of the lightness scale.
    #[text("white")] White,
    /// The base name for a neutral color with negligible chroma.
    #[text("gray")] Gray,
    /// The pink hue family, including hues near the wrap at 360 degrees.
    #[text("pink")] Pink,
    /// The hue between pink and red.
    #[text("pink red")] PinkRed,
    /// The red hue family.
    #[text("red")] Red,
    /// The hue between red and orange.
    #[text("red orange")] RedOrange,
    /// The name for orange at low lightness.
    #[text("brown")] Brown,
    /// The name for orange yellow at low lightness.
    #[text("brown yellow")] BrownYellow,
    /// The orange hue family.
    #[text("orange")] Orange,
    /// The hue between orange and yellow.
    #[text("orange yellow")] OrangeYellow,
    /// The yellow hue family.
    #[text("yellow")] Yellow,
    /// The hue between yellow and green.
    #[text("yellow green")] YellowGreen,
    /// The green hue family.
    #[text("green")] Green,
    /// The hue between green and cyan.
    #[text("green cyan")] GreenCyan,
    /// The cyan hue family.
    #[text("cyan")] Cyan,
    /// The hue between cyan and blue.
    #[text("cyan blue")] CyanBlue,
    /// The blue hue family.
    #[text("blue")] Blue,
    /// The hue between blue and purple.
    #[text("blue purple")] BluePurple,
    /// The purple hue family.
    #[text("purple")] Purple,
    /// The hue between purple and magenta.
    #[text("purple magenta")] PurpleMagenta,
    /// The magenta hue family.
    #[text("magenta")] Magenta,
    /// The hue between magenta and pink.
    #[text("magenta pink")] MagentaPink,
    /// The modifier for the lowest lightness band.
    #[text("very dark")] VeryDark,
    /// The modifier for colors darker than the middle band.
    #[text("dark")] Dark,
    /// The modifier for colors lighter than the middle band.
    #[text("light")] Light,
    /// The modifier for the highest lightness band.
    #[text("very light")] VeryLight,
    /// The low-chroma modifier for light colors.
    #[text("pale")] Pale,
    /// The low-chroma modifier for medium and dark colors.
    #[text("grayish")] Grayish,
    /// The modifier for colors with high chroma.
    #[text("vibrant")] Vibrant,
    /// The lightness, chroma and hue in the language's order.
    #[text("{0} {1} {2}")] Name(String, String, String),
    /// The color name followed by its degree of transparency.
    #[text("{0}, {1}% transparent")] Transparent(String, String),
}

use ColorNameMessage as M;

crate::translations! {
    /// German assistive color names. Add this to the app's German language pack.
    pub ColorNamesGerman for ColorNameMessage as "de" {
        M::Palette => "Farbfelder",
        M::Black => "Schwarz",
        M::White => "Weiß",
        M::Gray => "Grau",
        M::Pink => "rosa",
        M::PinkRed => "rosarot",
        M::Red => "rot",
        M::RedOrange => "rotorange",
        M::Brown => "braun",
        M::BrownYellow => "braungelb",
        M::Orange => "orange",
        M::OrangeYellow => "orangegelb",
        M::Yellow => "gelb",
        M::YellowGreen => "gelbgrün",
        M::Green => "grün",
        M::GreenCyan => "grüncyan",
        M::Cyan => "cyan",
        M::CyanBlue => "cyanblau",
        M::Blue => "blau",
        M::BluePurple => "blaulila",
        M::Purple => "lila",
        M::PurpleMagenta => "lilamagenta",
        M::Magenta => "magenta",
        M::MagentaPink => "magentarosa",
        M::VeryDark => "sehr dunkles",
        M::Dark => "dunkles",
        M::Light => "helles",
        M::VeryLight => "sehr helles",
        M::Pale => "blasses",
        M::Grayish => "gräuliches",
        M::Vibrant => "lebhaftes",
        M::Name(light, chroma, hue) => "{light} {chroma} {hue}",
        M::Transparent(name, percent) => "{name}, zu {percent} % transparent",
    }
}

const GRAY: f32 = 0.001;
const DARK: f32 = 0.55;
const HUES: [(f32, M, M); 10] = [
    (0.0, M::Pink, M::PinkRed), (15.0, M::Red, M::RedOrange),
    (48.0, M::Orange, M::OrangeYellow), (94.0, M::Yellow, M::YellowGreen),
    (135.0, M::Green, M::GreenCyan), (175.0, M::Cyan, M::CyanBlue),
    (264.0, M::Blue, M::BluePurple), (284.0, M::Purple, M::PurpleMagenta),
    (320.0, M::Magenta, M::MagentaPink), (349.0, M::Pink, M::Pink),
];

fn hue_and_lightness(color: Oklch) -> (&'static M, f32) {
    if color.c < GRAY { return (&M::Gray, color.l); }
    let h = crate::math::rem_euclid(color.h, 360.0);
    let index = HUES.partition_point(|entry| entry.0 <= h).saturating_sub(1);
    let (start, name, mix) = &HUES[index];
    let end = HUES.get(index + 1).map_or(360.0, |entry| entry.0);
    let mixed = h > (start + end) / 2.0;
    if index == 2 {
        if color.l < 0.68 { return (if mixed { &M::BrownYellow } else { &M::Brown }, color.l); }
        return (if mixed { mix } else { name }, color.l - 0.68 + DARK);
    }
    (if mixed || (index == 3 && color.l < 0.85) { mix } else { name }, color.l)
}

/// The hue family of a color, named in the current language pack.
pub(super) fn hue_name(color: Rgba) -> String {
    crate::strings::text(hue_and_lightness(color.to_oklch()).0)
}

/// A perceptual name in the current language pack, including the translucency
/// where the color has an alpha channel. For example, sRGB red is "vibrant red".
pub fn color_name(color: Rgba) -> String {
    let perceptual = color.to_oklch();
    if perceptual.l > 0.999 { return crate::strings::text(&M::White); }
    if perceptual.l < 0.001 { return crate::strings::text(&M::Black); }
    let (hue, lightness) = hue_and_lightness(perceptual);
    let light = if lightness < 0.30 { Some(M::VeryDark) }
        else if lightness < DARK { Some(M::Dark) }
        else if lightness < 0.70 { None }
        else if lightness < 0.85 { Some(M::Light) }
        else { Some(M::VeryLight) };
    let chroma = if (GRAY..=0.10).contains(&perceptual.c) {
        Some(if lightness >= 0.70 { M::Pale } else { M::Grayish })
    } else { (perceptual.c >= 0.15).then_some(M::Vibrant) };
    let word = |m: Option<M>| m.as_ref().map_or_else(String::new, crate::strings::text);
    let name = M::Name(word(light), word(chroma), crate::strings::text(hue));
    let name = crate::strings::text(&name).split_whitespace().collect::<alloc::vec::Vec<_>>().join(" ");
    if color.a < 1.0 {
        let percent = libm::roundf((1.0 - color.a.clamp(0.0, 1.0)) * 100.0) as u32;
        crate::strings::text(&M::Transparent(name, crate::intl::number(percent)))
    } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perceptual_names_match_the_react_aria_css_color_samples() {
        for (value, expected) in [
            (0xffff00, "very light vibrant yellow"),
            (0x800080, "dark vibrant magenta"),
            (0xff0000, "vibrant red"),
            (0x800000, "dark vibrant red"),
            (0xff00ff, "light vibrant magenta"),
            (0x008000, "dark vibrant green"),
            (0x00ff00, "very light vibrant green"),
            (0x808000, "yellow green"),
            (0x000080, "very dark vibrant blue"),
            (0x0000ff, "dark vibrant blue"),
            (0x008080, "dark grayish cyan"),
            (0x00ffff, "very light vibrant cyan"),
            (0xfaebd7, "light pale orange yellow"),
            (0x7fffd4, "very light green cyan"),
            (0x8a2be2, "dark vibrant purple"),
            (0xa52a2a, "dark vibrant red"),
            (0x5f9ea0, "grayish cyan"),
            (0x7fff00, "very light vibrant green"),
            (0xd2691e, "vibrant brown"),
            (0xff7f50, "light vibrant red orange"),
            (0x6495ed, "cyan blue"),
            (0xdc143c, "vibrant red"),
            (0x00ffff, "very light vibrant cyan"),
            (0x00008b, "very dark vibrant blue"),
            (0x008b8b, "grayish cyan"),
            (0xb8860b, "brown yellow"),
            (0xa9a9a9, "light gray"),
            (0x006400, "dark green"),
            (0xbdb76b, "light pale yellow green"),
            (0x8b008b, "dark vibrant magenta"),
            (0x556b2f, "dark grayish yellow green"),
            (0xff8c00, "vibrant orange"),
            (0x9932cc, "dark vibrant purple magenta"),
            (0x8b0000, "dark vibrant red"),
            (0xe9967a, "light red orange"),
            (0x8fbc8f, "light pale green"),
            (0x483d8b, "dark purple"),
            (0x2f4f4f, "dark grayish cyan"),
            (0x00ced1, "light cyan"),
            (0xff1493, "vibrant pink"),
            (0x00bfff, "light vibrant cyan blue"),
            (0x696969, "dark gray"),
            (0x1e90ff, "vibrant cyan blue"),
            (0xb22222, "dark vibrant red"),
            (0x228b22, "vibrant green"),
            (0xffd700, "very light vibrant yellow"),
            (0xdaa520, "orange yellow"),
            (0x808080, "gray"),
            (0xadff2f, "very light vibrant yellow green"),
            (0xff69b4, "light vibrant pink"),
            (0xcd5c5c, "red"),
            (0x4b0082, "dark vibrant purple"),
            (0xf0e68c, "very light yellow"),
            (0xe6e6fa, "very light pale purple"),
            (0x7cfc00, "very light vibrant green"),
            (0x90ee90, "very light vibrant green"),
            (0xffa07a, "light red orange"),
            (0x778899, "grayish cyan blue"),
            (0x32cd32, "light vibrant green"),
            (0x0000cd, "dark vibrant blue"),
            (0x9370db, "vibrant purple"),
            (0x00fa9a, "very light vibrant green cyan"),
            (0x48d1cc, "light cyan"),
            (0xc71585, "vibrant pink"),
            (0x191970, "very dark blue"),
            (0xffe4b5, "light pale orange yellow"),
            (0x6b8e23, "yellow green"),
            (0xffa500, "vibrant orange"),
            (0xff4500, "vibrant red orange"),
            (0x98fb98, "very light vibrant green"),
            (0xafeeee, "very light pale cyan"),
            (0xffefd5, "light pale orange yellow"),
            (0xcd853f, "brown"),
            (0x4169e1, "vibrant blue"),
            (0x8b4513, "dark brown"),
            (0xf4a460, "orange"),
            (0x6a5acd, "dark vibrant purple"),
            (0xff6347, "vibrant red orange"),
            (0xd2b48c, "grayish orange yellow"),
            (0x008080, "dark grayish cyan"),
            (0xee82ee, "light vibrant magenta"),
            (0x9acd32, "light vibrant yellow green"),

        ] {
            let color = crate::style::rgb(value);
            assert_eq!(color_name(color), expected, "color #{value:06X}");
        }
    }

    #[test]
    fn a_color_name_can_include_lightness_chroma_and_transparency() {
        use crate::style::Hsla;

        for (color, expected) in [
            (Hsla { h: 30.0, s: 0.0, l: 0.225, a: 1.0 }, "dark gray"),
            (Hsla { h: 30.0, s: 0.5, l: 1.0, a: 1.0 }, "white"),
            (Hsla { h: 30.0, s: 1.0, l: 0.0, a: 1.0 }, "black"),
            (Hsla { h: 30.0, s: 0.39, l: 0.25, a: 1.0 }, "dark grayish brown"),
            (Hsla { h: 30.0, s: 1.0, l: 0.50, a: 1.0 }, "vibrant orange"),
            (Hsla { h: 30.0, s: 1.0, l: 0.80, a: 1.0 }, "light pale orange"),
            (Hsla { h: 0.0, s: 1.0, l: 0.5, a: 0.2 }, "vibrant red, 80% transparent"),
        ] {
            assert_eq!(color_name(color.into()), expected);
        }
    }
}
