//! Themes: named color tokens (`colors().primary`, `colors().muted_foreground`)
//! with GPUI-Kit's token names and shadcn's neutral palette for the defaults.
//!
//! The current theme is a signal: switching it re-resolves every style that
//! uses a token.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
mod tokens;
pub mod scale;
pub use scale::{FontStack, FontToken, RadiusToken, SpaceToken, TextToken, TypeStep, font_token_views, radius_token_views, space_token_views, text_token_views};

pub use tokens::{ColorToken, ThemeColors, color_token_views};

/// The theme's color tokens, as GPUI-Kit's `cx.theme()` colors:
/// `.bg(colors().primary).text_color(colors().primary_foreground)`.
pub fn colors() -> &'static ThemeColors {
    &tokens::COLORS
}

use crate::reactive::{Memo, RawSignal, Scope};
use crate::view::View;
use crate::style::{Rgba, rgb};
use core::cell::OnceCell;
use alloc::rc::Rc;

/// A set of token colors.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    /// Whether `dark:` variants apply.
    pub dark: bool,
    /// The radius `rounded-theme` resolves to.
    pub radius: f32,
    /// Durations and distances of transitions (`crate::motion`).
    pub motion: crate::motion::MotionTokens,
    /// Spacing, radii, the type scale and fonts (`scale`).
    scales: scale::Scales,
    colors: Vec<Rgba>,
}

fn table(entries: &[(u32, f32)]) -> Vec<Rgba> {
    entries.iter().map(|&(hex, alpha)| rgb(hex).with_alpha(alpha)).collect()
}

impl Theme {
    /// shadcn's neutral light theme.
    pub fn light() -> Self {
        Self { name: "Default Light".into(), dark: false, radius: 6.0, motion: Default::default(), scales: Default::default(), colors: table(tokens::LIGHT) }
    }

    /// Ink on paper: a wireframe mode with no design opinion. Surfaces are
    /// white, and text, borders, rings and filled accents black (white text
    /// on them); hover, active and selection are light gray, so interaction
    /// stays visible. No radius, no motion; the spacing and type scales stay
    /// craft's, since zero would hide content.
    pub fn wireframe() -> Self {
        let motion = crate::motion::MotionTokens { fast: 0.0, normal: 0.0, slow: 0.0, dialog: 0.0, toast_enter: 0.0, toast_exit: 0.0, ..Default::default() };
        Self { name: "Wireframe".into(), dark: false, radius: 0.0, motion, scales: Default::default(), colors: table(tokens::WIREFRAME) }
    }

    /// shadcn's neutral dark theme.
    pub fn dark() -> Self {
        Self { name: "Default Dark".into(), dark: true, radius: 6.0, motion: Default::default(), scales: Default::default(), colors: table(tokens::DARK) }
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
}

/// A shared theme compared by identity, so setting a theme always notifies.
#[derive(Clone, Debug)]
pub struct ThemeRef(pub Rc<Theme>);

impl PartialEq for ThemeRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

crate::local::ui_local! {
    static THEME: OnceCell<RawSignal<ThemeRef>> = OnceCell::new();
}

/// The window's theme: owned by the runtime for the program's life.
fn theme_signal() -> RawSignal<ThemeRef> {
    THEME.with(|cell| *cell.get_or_init(|| RawSignal::new(ThemeRef(Rc::new(Theme::light())))))
}

/// A theme provider's place in the inheritance tree (`crate::inherit`):
/// compared by identity, as `ThemeRef`.
#[derive(Clone)]
struct ThemeNode(crate::inherit::Node<Rc<Theme>>);

impl PartialEq for ThemeNode {
    fn eq(&self, other: &Self) -> bool {
        let same = |a: &Option<Rc<Theme>>, b: &Option<Rc<Theme>>| match (a, b) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        Rc::ptr_eq(&self.0.resolved, &other.0.resolved) && self.0.offers == other.0.offers && same(&self.0.offering, &other.0.offering) && same(&self.0.scope, &other.0.scope)
    }
}

/// A theme for one subtree (`with_theme`, `with_theme_edits`): its memo, in
/// the subtree's scope, which outlives every binding that finds it.
struct ScopedTheme;

impl crate::reactive::ScopedKey for ScopedTheme {
    type Value<'a> = Memo<ThemeNode>;
}

/// The window's theme, subscribing.
fn root_theme() -> Rc<Theme> {
    theme_signal().get().map(|theme| theme.0).unwrap_or_else(|| Rc::new(Theme::light()))
}

/// The theme that applies here: the nearest enclosing provider's
/// (`scope::nearest`, verified), else the window's. Reactive.
pub fn theme() -> Rc<Theme> {
    match crate::reactive::ambient_scoped::<ScopedTheme, _>(|memo| memo.get().0.resolved) {
        Some(theme) => theme,
        None => root_theme(),
    }
}

/// Changes to the theme a subtree inherits, and to how it inherits it: the
/// theme counterpart of `LayoutEdit`. Unset parts keep the inherited value.
#[derive(Clone, Debug, Default)]
pub struct ThemeEdit {
    pub colors: Vec<(ColorToken, Rgba)>,
    pub radius: Option<f32>,
    pub dark: Option<bool>,
    pub motion: Option<crate::motion::MotionTokens>,
    /// Where the edited theme starts (`None`: the mode above, else
    /// `Inherit::DEFAULT`, the nearest offering provider's, else the window's).
    pub inherit: Option<crate::inherit::Inherit<Rc<Theme>>>,
    /// Whether this subtree's theme is offered to the lookups below
    /// (`None`: yes).
    pub offers: Option<bool>,
}

impl ThemeEdit {
    pub fn new() -> Self { Self::default() }

    pub fn color(mut self, token: ColorToken, color: Rgba) -> Self {
        self.colors.push((token, color));
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }

    pub fn dark(mut self, dark: bool) -> Self {
        self.dark = Some(dark);
        self
    }

    pub fn motion(mut self, motion: crate::motion::MotionTokens) -> Self {
        self.motion = Some(motion);
        self
    }

    pub fn inherit(mut self, inherit: crate::inherit::Inherit<Rc<Theme>>) -> Self {
        self.inherit = Some(inherit);
        self
    }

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
        if let Some(radius) = self.radius { theme.radius = radius; }
        if let Some(dark) = self.dark { theme.dark = dark; }
        if let Some(motion) = &self.motion { theme.motion = motion.clone(); }
        theme
    }

    /// Whether it changes the theme itself (not only how it is inherited).
    fn changes_tokens(&self) -> bool {
        !self.colors.is_empty() || self.radius.is_some() || self.dark.is_some() || self.motion.is_some()
    }
}

impl From<crate::inherit::Inherit<Rc<Theme>>> for ThemeEdit {
    fn from(inherit: crate::inherit::Inherit<Rc<Theme>>) -> Self { ThemeEdit::new().inherit(inherit) }
}

/// Mount `children` with their own theme: `make` runs reactively, so the
/// scope can switch themes without touching the rest of the window. The
/// theme replaces what is inherited; `with_theme_edits` changes it instead.
pub fn with_theme<'a>(make: impl Fn() -> Theme + 'a, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    crate::view::provide_with(move |cx| provide_theme(cx, make, false), children)
}

/// Mount `children` with the theme they inherit changed by `edit`, which
/// also says where it is inherited from (`ThemeEdit::inherit`) and whether
/// it is offered further down. Reactive: a theme switch above flows through.
pub fn with_theme_edits<'a>(edit: impl Into<ThemeEdit>, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    let edit = edit.into();
    crate::view::provide_with(move |cx| install_theme(cx, edit.inherit.clone(), edit.offers, false, move |base| {
        if edit.changes_tokens() { Rc::new(edit.apply(&base)) } else { base }
    }), children)
}

/// Provide the theme `make` makes, reactively, in `cx` (a design scope when
/// `scope`).
pub(crate) fn provide_theme<'s, 'a>(cx: Scope<'s, 'a>, make: impl Fn() -> Theme + 's, scope: bool) {
    install_theme(cx, None, None, scope, move |_| Rc::new(make()));
}

/// Install a theme provider: `own` makes its theme from the inherited one,
/// inside a memo, so both the window's theme and the providers above are
/// read reactively.
fn install_theme<'s, 'a>(cx: Scope<'s, 'a>, mode: Option<crate::inherit::Inherit<Rc<Theme>>>, offers: Option<bool>, scope: bool, own: impl Fn(Rc<Theme>) -> Rc<Theme> + 's) {
    let above: Option<&'s Memo<ThemeNode>> = cx.with_scoped::<ScopedTheme, _>(|memo| memo);
    let current = cx.memo(move || {
        let above = above.map(|memo| memo.get().0);
        ThemeNode(crate::inherit::Node::under(above.as_ref(), mode.clone(), root_theme(), offers, scope, &own))
    });
    cx.provide_scoped::<ScopedTheme>(current);
}

/// The current theme, without subscribing.
pub(crate) fn current_theme() -> Rc<Theme> {
    crate::reactive::untrack(theme)
}

/// Switch the current theme.
pub fn set_theme(theme: Theme) {
    theme_signal().set(ThemeRef(Rc::new(theme)));
}

/// Switch between the default light and dark themes.
pub fn toggle_dark() {
    let dark = crate::reactive::untrack(|| theme().dark);
    set_theme(if dark { Theme::light() } else { Theme::dark() });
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
