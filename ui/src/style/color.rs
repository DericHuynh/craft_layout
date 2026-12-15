//! Color spaces and color math: OKLCH and OKLab (perceptual, as CSS Color
//! 4/5), mixing, and WCAG contrast.
//!
//! [`oklch`] builds a color the way designers pick them (lightness,
//! chroma, hue), mapped into sRGB by reducing chroma until it fits, as CSS
//! does. [`Color::mix`](super::Color::mix) mixes in OKLab, CSS
//! `color-mix(in oklab, …)`'s space, so a mix halfway between two colors
//! looks halfway. [`contrast_color`] is CSS's `contrast-color()`: white or
//! black, whichever reads better on a background. [`Rgba::contrast_ratio`]
//! is WCAG 2's.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::Rgba;

/// A color in OKLCH: lightness `0..=1`, chroma `0..` (about 0.37 at most in
/// sRGB), hue in degrees, alpha `0..=1`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Oklch {
    /// Lightness, `0..=1`.
    pub l: f32,
    /// Chroma, from 0 (gray); about 0.37 at most in sRGB.
    pub c: f32,
    /// Hue, in degrees.
    pub h: f32,
    /// Alpha, `0..=1`.
    pub a: f32,
}

/// A color in OKLab: lightness and two opponent axes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Oklab {
    /// Lightness, `0..=1`.
    pub l: f32,
    /// Green (negative) to red (positive).
    pub a: f32,
    /// Blue (negative) to yellow (positive).
    pub b: f32,
}

/// An sRGB color from OKLCH, as CSS's `oklch(l c h)`: lightness `0..=1`,
/// chroma, hue in degrees. Out-of-gamut colors keep their lightness and hue
/// and lose chroma until they fit (CSS Color 4's gamut mapping, by
/// bisection on chroma).
pub fn oklch(l: f32, c: f32, h: f32) -> Rgba {
    Oklch { l, c, h, a: 1.0 }.to_rgba()
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { libm::powf((c + 0.055) / 1.055, 2.4) }
}

fn from_linear(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * libm::powf(c, 1.0 / 2.4) - 0.055 }
}

impl Oklab {
    /// From linear sRGB (Björn Ottosson's matrices).
    fn from_linear([r, g, b]: [f32; 3]) -> Oklab {
        let l = libm::cbrtf(0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_99 * b);
        let m = libm::cbrtf(0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b);
        let s = libm::cbrtf(0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b);
        Oklab {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }

    fn to_linear(self) -> [f32; 3] {
        let l = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;
        let (l, m, s) = (l * l * l, m * m * m, s * s * s);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }
}

impl Oklch {
    fn to_oklab(self) -> Oklab {
        let h = self.h.to_radians();
        Oklab { l: self.l, a: self.c * libm::cosf(h), b: self.c * libm::sinf(h) }
    }

    /// The sRGB color, gamut-mapped by reducing chroma.
    pub fn to_rgba(self) -> Rgba {
        let l = self.l.clamp(0.0, 1.0);
        let fits = |c: f32| {
            let [r, g, b] = Oklch { l, c, ..self }.to_oklab().to_linear();
            let eps = 1e-4;
            [r, g, b].iter().all(|v| (-eps..=1.0 + eps).contains(v))
        };
        let mut c = self.c.max(0.0);
        if !fits(c) {
            let (mut lo, mut hi) = (0.0, c);
            for _ in 0..24 {
                let mid = (lo + hi) / 2.0;
                if fits(mid) { lo = mid } else { hi = mid }
            }
            c = lo;
        }
        let [r, g, b] = Oklch { l, c, ..self }.to_oklab().to_linear();
        Rgba { r: from_linear(r.clamp(0.0, 1.0)), g: from_linear(g.clamp(0.0, 1.0)), b: from_linear(b.clamp(0.0, 1.0)), a: self.a }
    }
}

impl Rgba {
    /// This color in OKLab.
    pub fn to_oklab(self) -> Oklab {
        Oklab::from_linear([to_linear(self.r), to_linear(self.g), to_linear(self.b)])
    }

    /// This color in OKLCH (hue 0 for grays).
    pub fn to_oklch(self) -> Oklch {
        let lab = self.to_oklab();
        let c = libm::sqrtf(lab.a * lab.a + lab.b * lab.b);
        let h = if c < 1e-4 { 0.0 } else { { let d = libm::atan2f(lab.b, lab.a).to_degrees(); if d < 0.0 { d + 360.0 } else { d } } };
        Oklch { l: lab.l, c, h, a: self.a }
    }

    /// `self` and `other` mixed in OKLab, with premultiplied alpha as CSS's
    /// `color-mix()`: `amount` 0 is `self`, 1 is `other`.
    pub fn mix(self, other: Rgba, amount: f32) -> Rgba {
        let t = amount.clamp(0.0, 1.0);
        let (x, y) = (self.to_oklab(), other.to_oklab());
        let a = self.a + (other.a - self.a) * t;
        if a <= 0.0 { return Rgba::TRANSPARENT; }
        // Premultiplied: a transparent end lends its alpha, not its color.
        let lerp = |p: f32, q: f32| (p * self.a + (q * other.a - p * self.a) * t) / a;
        let lab = Oklab { l: lerp(x.l, y.l), a: lerp(x.a, y.a), b: lerp(x.b, y.b) };
        let [r, g, b] = lab.to_linear();
        Rgba { r: from_linear(r.clamp(0.0, 1.0)), g: from_linear(g.clamp(0.0, 1.0)), b: from_linear(b.clamp(0.0, 1.0)), a }
    }

    /// WCAG 2's relative luminance (alpha ignored).
    pub fn luminance(self) -> f32 {
        0.2126 * to_linear(self.r) + 0.7152 * to_linear(self.g) + 0.0722 * to_linear(self.b)
    }

    /// WCAG 2's contrast ratio, from 1 to 21. Body text needs 4.5, large or
    /// bold text and controls 3.
    pub fn contrast_ratio(self, other: Rgba) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// `self` drawn over the opaque `under`: what the eye sees.
    pub fn over(self, under: Rgba) -> Rgba {
        let a = self.a.clamp(0.0, 1.0);
        Rgba { r: self.r * a + under.r * (1.0 - a), g: self.g * a + under.g * (1.0 - a), b: self.b * a + under.b * (1.0 - a), a: 1.0 }
    }
}

/// White or black, whichever contrasts more with `background`, as CSS's
/// `contrast-color()`. Resolved against the theme, so a token background
/// keeps it right through a theme switch.
pub fn contrast_color(background: impl Into<super::Color>) -> super::Color {
    derive(Derived::Contrast(background.into().base()))
}

/// What a [`DerivedColor`] computes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Derived {
    /// Two colors mixed in OKLab, `0` the first and `1` the second.
    Mix(super::BaseColor, super::BaseColor, f32),
    /// White or black, whichever reads better on a background.
    Contrast(super::BaseColor),
}

impl Derived {
    pub(crate) fn resolve(self, theme: &crate::theme::Theme) -> Rgba {
        match self {
            Derived::Mix(a, b, amount) => a.resolve(theme).mix(b.resolve(theme), amount),
            Derived::Contrast(background) => contrast_of(background.resolve(theme).over(theme.color(crate::theme::ColorToken::Background))),
        }
    }

    pub(crate) fn base(self) -> super::BaseColor {
        match self {
            Derived::Mix(base, ..) | Derived::Contrast(base) => base,
        }
    }

    pub(crate) fn is_token(self) -> bool {
        let token = |b: super::BaseColor| matches!(b, super::BaseColor::Token(..));
        match self {
            Derived::Mix(a, b, _) => token(a) || token(b),
            Derived::Contrast(b) => token(b),
        }
    }
}

/// A mix or contrast, interned: four bytes in a [`Color`](super::Color),
/// equal colors equal keys.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DerivedColor(u32);

crate::local::ui_local! {
    static DERIVED: core::cell::RefCell<Vec<Derived>> = core::cell::RefCell::new(Vec::new());
}

impl DerivedColor {
    /// What this key computes.
    pub fn get(self) -> Derived {
        DERIVED.with(|table| table.borrow()[self.0 as usize])
    }
}

/// The color computing `derived`, interned (an equal one reuses its key).
pub(crate) fn derive(derived: Derived) -> super::Color {
    let key = DERIVED.with(|table| {
        let mut table = table.borrow_mut();
        match table.iter().position(|d| *d == derived) {
            Some(i) => i as u32,
            None => { table.push(derived); (table.len() - 1) as u32 }
        }
    });
    super::Color::Derived(DerivedColor(key))
}

/// The better of white and black on `background`.
pub(crate) fn contrast_of(background: Rgba) -> Rgba {
    if Rgba::WHITE.contrast_ratio(background) >= Rgba::BLACK.contrast_ratio(background) { Rgba::WHITE } else { Rgba::BLACK }
}
