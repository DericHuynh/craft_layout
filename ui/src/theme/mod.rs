//! Themes: named color tokens (`colors().primary`, `colors().muted_foreground`)
//! with GPUI-Kit's token names and shadcn's neutral palette for the defaults.
//!
//! The current theme is a signal: switching it re-resolves every style that
//! uses a token.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
mod tokens;

pub use tokens::ThemeColors;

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
    colors: Vec<Rgba>,
}

fn table(entries: &[(u32, f32)]) -> Vec<Rgba> {
    entries.iter().map(|&(hex, alpha)| rgb(hex).with_alpha(alpha)).collect()
}

impl Theme {
    /// shadcn's neutral light theme.
    pub fn light() -> Self {
        Self { name: "Default Light".into(), dark: false, radius: 6.0, colors: table(tokens::LIGHT) }
    }

    /// shadcn's neutral dark theme.
    pub fn dark() -> Self {
        Self { name: "Default Dark".into(), dark: true, radius: 6.0, colors: table(tokens::DARK) }
    }

    /// The color of `token`, such as `"primary-foreground"`.
    pub fn color(&self, token: &str) -> Option<Rgba> {
        token_id(token).map(|id| self.colors[id as usize])
    }

    /// This theme with `token` set to `color`.
    pub fn with(mut self, token: &str, color: Rgba) -> Self {
        if let Some(id) = token_id(token) {
            self.colors[id as usize] = color;
        }
        self
    }

    pub(crate) fn token(&self, id: u16) -> Rgba {
        self.colors[id as usize]
    }
}

pub(crate) fn token_id(name: &str) -> Option<u16> {
    tokens::TOKENS.iter().position(|&token| token == name).map(|id| id as u16)
}

/// Every token name, for documentation and stories.
pub fn token_names() -> &'static [&'static str] {
    tokens::TOKENS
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

/// A theme for one subtree (`theme_scope`): its memo, in the subtree's
/// scope, which outlives every binding that finds it.
struct ScopedTheme;

impl crate::reactive::ScopedKey for ScopedTheme {
    type Value<'a> = Memo<ThemeRef>;
}

/// The theme that applies here: the nearest enclosing `theme_scope`'s
/// (`scope::nearest`, verified), else the window's. Reactive.
pub fn theme() -> Rc<Theme> {
    match crate::reactive::ambient_scoped::<ScopedTheme, _>(|memo| memo.get().0) {
        Some(theme) => theme,
        None => theme_signal().get().map(|theme| theme.0).unwrap_or_else(|| Rc::new(Theme::light())),
    }
}

/// Mount `children` with their own theme: `make` runs reactively, so the
/// scope can switch themes without touching the rest of the window.
pub fn theme_scope<'a>(make: impl Fn() -> Theme + 'a, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    crate::view::provide_with(move |cx| {
        let current = cx.memo(move || ThemeRef(Rc::new(make())));
        cx.provide_scoped::<ScopedTheme>(current);
    }, children)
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
