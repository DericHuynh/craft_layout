//! Themes: named color tokens (`colors().primary`, `colors().muted_foreground`)
//! with GPUI-Kit's token names and shadcn's neutral palette for the defaults.
//!
//! The current theme is a signal: switching it re-resolves every style that
//! uses a token.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
mod tokens;
pub(crate) mod scale;
mod control;
mod extension;
pub use control::{ControlMetrics, ControlScale};
pub use extension::ThemeExtension;
pub use scale::{FontStack, FontToken, RadiusToken, Scales, SpaceToken, TextToken, TypeStep, radius, space, text_step, font_token_views, radius_token_views, space_token_views, text_token_views};

pub use tokens::{ColorToken, ThemeColors, color_token_views};

/// The theme's color tokens, as GPUI-Kit's `cx.theme()` colors:
/// `.bg(colors().primary).text_color(colors().primary_foreground)`.
pub fn colors() -> &'static ThemeColors {
    &tokens::COLORS
}

use crate::style::{Rgba, rgb};
use alloc::rc::Rc;

/// A set of token colors.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Its display name, as `"Default Light"`.
    pub name: String,
    /// Whether `dark:` variants apply.
    pub dark: bool,
    /// The radius `rounded-theme` resolves to.
    pub radius: f32,
    /// Durations and distances of transitions (`crate::motion`).
    pub motion: crate::motion::MotionTokens,
    /// What controls measure at each size ([`ControlScale`]): `Size`'s
    /// metrics read it, so a theme rescales every control at once.
    pub controls: ControlScale,
    /// Spacing, radii, the type scale and fonts (`scale`).
    scales: scale::Scales,
    colors: Vec<Rgba>,
    /// Values apps and libraries set on it, by type ([`ThemeExtension`]).
    extensions: extension::Extensions,
}

fn table(entries: &[(u32, f32)]) -> Vec<Rgba> {
    entries.iter().map(|&(hex, alpha)| rgb(hex).with_alpha(alpha)).collect()
}

impl Theme {
    /// shadcn's neutral light theme.
    pub fn light() -> Self {
        Self { name: "Default Light".into(), dark: false, radius: 6.0, motion: Default::default(), controls: Default::default(), scales: Default::default(), colors: table(tokens::LIGHT), extensions: Default::default() }
    }

    /// Ink on paper: a wireframe mode with no design opinion. Surfaces are
    /// white, and text, borders, rings and filled accents black (white text
    /// on them); hover, active and selection are light gray, so interaction
    /// stays visible. No radius (controls' corners too), no motion; the
    /// spacing, type and control scales stay craft's, since zero would hide
    /// content.
    pub fn wireframe() -> Self {
        let motion = crate::motion::MotionTokens { fast: 0.0, normal: 0.0, slow: 0.0, dialog: 0.0, toast_enter: 0.0, toast_exit: 0.0, ..Default::default() };
        Self { name: "Wireframe".into(), dark: false, radius: 0.0, motion, controls: ControlScale::default().with_radius(0.0), scales: Default::default(), colors: table(tokens::WIREFRAME), extensions: Default::default() }
    }

    /// shadcn's neutral dark theme.
    pub fn dark() -> Self {
        Self { name: "Default Dark".into(), dark: true, radius: 6.0, motion: Default::default(), controls: Default::default(), scales: Default::default(), colors: table(tokens::DARK), extensions: Default::default() }
    }

    /// The color of `token`.
    pub fn color(&self, token: ColorToken) -> Rgba {
        self.colors[token.index()]
    }

    /// This theme with `token` set to `color`.
    pub fn with(mut self, token: ColorToken, color: Rgba) -> Self {
        self.colors[token.index()] = color;
        self
    }

    /// This theme with `accent` as its primary color, and every color that
    /// sits on or beside it derived so that text stays legible (as COSMIC
    /// derives its palette): the foreground on it is white or black,
    /// whichever reads better (at least 4.5:1, whatever the accent); hover
    /// and pressed move away from that foreground, so they never lose
    /// contrast; links take the accent moved toward the theme's foreground
    /// until they read on its background. The focus ring adjusts the
    /// accent enough to stay visible on the theme's neutral surfaces, and
    /// the sidebar's primary follows the accent. A translucent accent is
    /// composited over the theme's background before the palette is derived.
    ///
    /// It takes `&self`, so the current theme can be changed in one line:
    /// `env::set(env::Theme, theme().with_accent(color).into())`.
    pub fn with_accent(&self, accent: Rgba) -> Self {
        let mut this = self.clone();
        this.accent_in_place(accent);
        this
    }

    fn accent_in_place(&mut self, accent: Rgba) {
        let background = self.color(ColorToken::Background);
        let accent = accent.over(background);
        let on = crate::style::color::contrast_of(accent);
        // Away from the foreground: darker under white text, lighter under black.
        let away = if on == Rgba::WHITE { Rgba::BLACK } else { Rgba::WHITE };
        let foreground = self.color(ColorToken::Foreground);
        let link = contrast_tone(accent, foreground, |color| color.contrast_ratio(background) >= 4.5);
        let surfaces = [ColorToken::Background, ColorToken::Muted, ColorToken::Popover, ColorToken::Sidebar]
            .map(|token| self.color(token).over(background));
        let ring = contrast_tone(accent, crate::style::color::contrast_of(background), |color| {
            surfaces.iter().all(|&surface| color.contrast_ratio(surface) >= 3.0)
        });
        for (token, color) in [
            (ColorToken::Primary, accent),
            (ColorToken::PrimaryForeground, on),
            (ColorToken::PrimaryHover, accent.mix(away, 0.1)),
            (ColorToken::PrimaryActive, accent.mix(away, 0.2)),
            (ColorToken::Ring, ring),
            (ColorToken::SidebarPrimary, accent),
            (ColorToken::SidebarPrimaryForeground, on),
            (ColorToken::LinkForeground, link),
            (ColorToken::LinkHoverForeground, link.mix(foreground, 0.2)),
            (ColorToken::LinkActiveForeground, link.mix(foreground, 0.3)),
        ] {
            self.colors[token.index()] = color;
        }
    }
}

/// The nearest accent shade toward `end` that meets the contrast check.
fn contrast_tone(accent: Rgba, end: Rgba, reads: impl Fn(Rgba) -> bool) -> Rgba {
    if reads(accent) { return accent; }
    (1u8..20).map(|step| accent.mix(end, f32::from(step) * 0.05))
        .find(|&tone| reads(tone)).unwrap_or(end)
}

/// A shared theme compared by identity, so setting a theme always notifies.
#[derive(Clone, Debug)]
pub struct ThemeRef(pub Rc<Theme>);

impl PartialEq for ThemeRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

crate::local::app_local! {
    // The window's theme. Who follows it reads `rx`'s theme version
    // (bumped by `env::set(env::Theme, ..)`).
    static THEME: core::cell::RefCell<Option<Rc<Theme>>> = core::cell::RefCell::new(None);
}

/// A subtree's theme on the new API (`env::provide(env::Theme, ..)`,
/// `env::refine(env::Theme, ..)`): a maker that builds its inheritance node from
/// the window's theme now, through the subtrees above, so an edit over the
/// window's theme follows a switch.
#[derive(Clone)]
pub(crate) struct RxTheme(pub(crate) Rc<dyn Fn() -> crate::inherit::Node<Rc<Theme>>>);

impl RxTheme {
    /// The theme it resolves to now.
    pub(crate) fn now(&self) -> Rc<Theme> { (self.0)().resolved }
}

/// A subtree theme over what the new API's context has above.
pub(crate) fn rx_theme(mode: Option<crate::inherit::Inherit<Rc<Theme>>>, offers: Option<bool>, scope: bool, own: Rc<dyn Fn(Rc<Theme>) -> Rc<Theme>>) -> RxTheme {
    let above = crate::rx::context::<RxTheme>();
    RxTheme(Rc::new(move || {
        let above = above.as_ref().map(|a| (a.0)());
        crate::inherit::Node::under(above.as_ref(), mode.clone(), root_theme(), offers, scope, |base| own(base))
    }))
}

fn root_theme() -> Rc<Theme> {
    THEME.with(|t| t.borrow_mut().get_or_insert_with(|| Rc::new(Theme::light())).clone())
}

crate::local::ui_local! {
    // The theme `theme` gives while `with_theme` runs: a look made again
    // where a style is computed, under its element's theme.
    static OVERRIDE: core::cell::RefCell<Option<Rc<Theme>>> = core::cell::RefCell::new(None);
}

/// Runs `f` with `theme` as what [`theme`] gives: a control's look made
/// again, where its style is computed, under the theme that applies to
/// its element now (`Element::live_look`).
pub(crate) fn with_theme<R>(theme: Rc<Theme>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Rc<Theme>>);
    impl Drop for Restore {
        fn drop(&mut self) { let old = self.0.take(); OVERRIDE.with(|o| *o.borrow_mut() = old); }
    }
    let _restore = Restore(OVERRIDE.with(|o| o.borrow_mut().replace(theme)));
    f()
}

/// The theme that applies here: the subtree's being built (`env::provide(env::Theme, ..)`,
/// `env::refine(env::Theme, ..)`), else the window's.
pub fn theme() -> Rc<Theme> {
    if let Some(theme) = OVERRIDE.with(|o| o.borrow().clone()) {
        return theme;
    }
    if let Some(theme) = crate::rx::context::<RxTheme>() {
        return theme.now();
    }
    root_theme()
}

/// Changes to the theme a subtree inherits, and to how it inherits it: the
/// theme counterpart of `LayoutEdit`. Unset parts keep the inherited value.
#[derive(Clone, Debug, Default)]
pub struct ThemeEdit {
    /// Token colors to replace, in order.
    pub colors: Vec<(ColorToken, Rgba)>,
    /// The radius `rounded-theme` resolves to.
    pub radius: Option<f32>,
    /// Whether `dark:` variants apply.
    pub dark: Option<bool>,
    /// Durations and distances of transitions.
    pub motion: Option<crate::motion::MotionTokens>,
    /// Whether this subtree's theme is offered to the lookups below
    /// (`None`: yes).
    pub offers: Option<bool>,
}

impl ThemeEdit {
    /// No change.
    pub fn new() -> Self { Self::default() }

    /// `token` set to `color`.
    pub fn color(mut self, token: ColorToken, color: Rgba) -> Self {
        self.colors.push((token, color));
        self
    }

    /// The theme radius set to `radius` pixels, and every control size's
    /// corner radius with it ([`ControlMetrics::radius`]).
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }

    /// `dark:` variants applied, or not.
    pub fn dark(mut self, dark: bool) -> Self {
        self.dark = Some(dark);
        self
    }

    /// Transitions timed by `motion`.
    pub fn motion(mut self, motion: crate::motion::MotionTokens) -> Self {
        self.motion = Some(motion);
        self
    }

    /// Whether this subtree's theme is offered to the lookups below.
    pub fn offers(mut self, offers: bool) -> Self {
        self.offers = Some(offers);
        self
    }

    /// `base` with these changes.
    pub fn apply(&self, base: &Theme) -> Theme {
        let mut theme = base.clone();
        for &(token, color) in &self.colors {
            theme.colors[token.index()] = color;
        }
        // Controls' corners follow (a button's is its size's radius).
        if let Some(radius) = self.radius { theme.radius = radius; theme.controls = theme.controls.clone().with_radius(radius); }
        if let Some(dark) = self.dark { theme.dark = dark; }
        if let Some(motion) = &self.motion { theme.motion = motion.clone(); }
        theme
    }

    /// Whether it changes the theme itself (not only how it is inherited).
    pub(crate) fn changes_tokens(&self) -> bool {
        !self.colors.is_empty() || self.radius.is_some() || self.dark.is_some() || self.motion.is_some()
    }
}

/// The current theme, without subscribing.
pub(crate) fn current_theme() -> Rc<Theme> {
    theme()
}

/// Switch the window's theme (`env::set(env::Theme, ..)`).
pub(crate) fn set_theme(theme: Theme) {
    THEME.with(|t| *t.borrow_mut() = Some(Rc::new(theme)));
    crate::rx::env::changed(crate::rx::env::Env::Theme);
}

#[cfg(test)]
mod token_tests {
    use super::*;

    /// WCAG contrast between two opaque colors.
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let lum = |c: Rgba| {
            let ch = |v: f32| if v <= 0.03928 { v / 12.92 } else { libm::powf((v + 0.055) / 1.055, 2.4) };
            0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn the_wireframe_theme_stays_readable() {
        use ColorToken::*;
        let t = Theme::wireframe();
        let text = [(Foreground, Background), (MutedForeground, Background), (PrimaryForeground, Primary), (DangerForeground, Danger),
            (PopoverForeground, Popover), (AccentForeground, Accent), (SecondaryForeground, Secondary), (PrimaryForeground, PrimaryHover),
            (Foreground, Selection), (Foreground, ListHover)];
        for (fg, bg) in text {
            let ratio = contrast(t.color(fg), t.color(bg));
            assert!(ratio >= 4.5, "{fg:?} on {bg:?}: {ratio}");
        }
        for edge in [Ring, Border, InputBorder] {
            let ratio = contrast(t.color(edge), t.color(Background));
            assert!(ratio >= 3.0, "{edge:?} on the background: {ratio}");
        }
        assert_eq!(t.radius, 0.0);
        assert_eq!(t.motion.normal, 0.0);
    }

    #[test]
    fn tokens_are_keys_into_the_table() {
        assert_eq!(ColorToken::ALL.len(), tokens::TOKENS.len());
        for (index, token) in ColorToken::ALL.into_iter().enumerate() {
            assert_eq!(token.index(), index, "{token:?}");
        }
        assert_eq!(ColorToken::PrimaryForeground.name(), "primary-foreground");
        let red = rgb(0xff0000);
        let theme = Theme::light().with(ColorToken::Ring, red);
        assert_eq!(theme.color(ColorToken::Ring), red);
        assert_ne!(Theme::light().color(ColorToken::Ring), red);
    }
}
