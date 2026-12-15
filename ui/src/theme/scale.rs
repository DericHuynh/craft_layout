//! Token families beyond color (`docs/history/STYLING.md` §4.2): spacing, radii, the
//! type scale and fonts, each an `#[open_enum]` naming a theme value
//! (`Names<kind::Token<V>>`), so a misspelled token is a compile error and a theme
//! restyles them all at once. Motion's family is [`crate::motion::Motion`].
//!
//! ```
//! use craft_ui::theme::{RadiusToken, SpaceToken, Theme};
//! let roomy = Theme::light().with_space(SpaceToken::Md, 16.0).with_radius(RadiusToken::Lg, 12.0);
//! assert_eq!(roomy.space(SpaceToken::Md), 16.0);
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;

/// A step of the spacing scale, in pixels.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpaceToken {
    /// 4px by default.
    Xs,
    /// 8px.
    Sm,
    /// 12px.
    Md,
    /// 16px.
    Lg,
    /// 24px.
    Xl,
    /// 32px.
    Xxl,
}

impl crate::name::Names<crate::name::kind::Token<f32>> for SpaceToken {}

/// A corner radius, in pixels.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RadiusToken {
    /// 4px by default.
    Sm,
    /// 6px: the theme's own radius (`rounded_md`).
    Md,
    /// 8px.
    Lg,
    /// 12px.
    Xl,
    /// Fully round.
    Full,
}

impl crate::name::Names<crate::name::kind::Token<f32>> for RadiusToken {}

/// A step of the type scale: a font size and its line height, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStep {
    /// The font size in pixels.
    pub size: f32,
    /// The line height in pixels.
    pub line_height: f32,
}

/// A step of the type scale.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextToken {
    /// 12 / 16 by default.
    Xs,
    /// 14 / 20.
    Sm,
    /// 16 / 24.
    Base,
    /// 18 / 28.
    Lg,
    /// 20 / 28.
    Xl,
    /// 24 / 32.
    Xxl,
}

impl crate::name::Names<crate::name::kind::Token<TypeStep>> for TextToken {}

/// A font family: the faces to try, in order. Data a theme holds; the text
/// engine shapes with the build's compiled font until it loads others.
#[derive(Clone, Debug, PartialEq)]
pub struct FontStack(pub Vec<String>);

/// A font role.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontToken {
    /// Body and interface text.
    Sans,
    /// Code and tabular figures.
    Mono,
}

impl crate::name::Names<crate::name::kind::Token<FontStack>> for FontToken {}

/// A theme's values for every family here.
#[derive(Clone, Debug, PartialEq)]
pub struct Scales {
    pub(crate) space: [f32; 6],
    pub(crate) radius: [f32; 5],
    pub(crate) text: [TypeStep; 6],
    pub(crate) fonts: [FontStack; 2],
}

impl Default for Scales {
    /// Tailwind's scale, which the kit's recipes use.
    fn default() -> Self {
        let step = |size, line_height| TypeStep { size, line_height };
        Scales {
            space: [4.0, 8.0, 12.0, 16.0, 24.0, 32.0],
            radius: [4.0, 6.0, 8.0, 12.0, 9999.0],
            text: [step(12.0, 16.0), step(14.0, 20.0), step(16.0, 24.0), step(18.0, 28.0), step(20.0, 28.0), step(24.0, 32.0)],
            fonts: [FontStack(alloc::vec!["Inter".into(), "system-ui".into()]), FontStack(alloc::vec!["JetBrains Mono".into(), "monospace".into()])],
        }
    }
}

fn space_index(token: SpaceToken) -> usize {
    match token.into_exhaustive() {
        space_token_views::Owned::Xs => 0,
        space_token_views::Owned::Sm => 1,
        space_token_views::Owned::Md => 2,
        space_token_views::Owned::Lg => 3,
        space_token_views::Owned::Xl => 4,
        space_token_views::Owned::Xxl => 5,
    }
}

fn radius_index(token: RadiusToken) -> usize {
    match token.into_exhaustive() {
        radius_token_views::Owned::Sm => 0,
        radius_token_views::Owned::Md => 1,
        radius_token_views::Owned::Lg => 2,
        radius_token_views::Owned::Xl => 3,
        radius_token_views::Owned::Full => 4,
    }
}

fn text_index(token: TextToken) -> usize {
    match token.into_exhaustive() {
        text_token_views::Owned::Xs => 0,
        text_token_views::Owned::Sm => 1,
        text_token_views::Owned::Base => 2,
        text_token_views::Owned::Lg => 3,
        text_token_views::Owned::Xl => 4,
        text_token_views::Owned::Xxl => 5,
    }
}

fn font_index(token: FontToken) -> usize {
    match token.into_exhaustive() {
        font_token_views::Owned::Sans => 0,
        font_token_views::Owned::Mono => 1,
    }
}

impl super::Theme {
    /// `token`'s spacing, in pixels.
    pub fn space(&self, token: SpaceToken) -> f32 {
        self.scales.space[space_index(token)]
    }

    /// `token`'s corner radius, in pixels.
    pub fn radius_of(&self, token: RadiusToken) -> f32 {
        self.scales.radius[radius_index(token)]
    }

    /// `token`'s font size and line height.
    pub fn text_step(&self, token: TextToken) -> TypeStep {
        self.scales.text[text_index(token)]
    }

    /// The font families `token` names.
    pub fn font(&self, token: FontToken) -> &FontStack {
        &self.scales.fonts[font_index(token)]
    }

    /// This theme with `token` set to `px` pixels.
    pub fn with_space(mut self, token: SpaceToken, px: f32) -> Self {
        self.scales.space[space_index(token)] = px;
        self
    }

    /// This theme with `token`'s radius set to `px` pixels (`Md` also sets the
    /// theme radius).
    pub fn with_radius(mut self, token: RadiusToken, px: f32) -> Self {
        self.scales.radius[radius_index(token)] = px;
        if token == RadiusToken::Md {
            self.radius = px;
        }
        self
    }

    /// This theme with `token`'s type step set to `step`.
    pub fn with_text(mut self, token: TextToken, step: TypeStep) -> Self {
        self.scales.text[text_index(token)] = step;
        self
    }

    /// This theme with `token`'s fonts set to `stack`.
    pub fn with_font(mut self, token: FontToken, stack: FontStack) -> Self {
        self.scales.fonts[font_index(token)] = stack;
        self
    }
}

/// `token`'s spacing in the current theme, in pixels:
/// `.padding(Sides::ALL, theme::space(SpaceToken::Md))`.
pub fn space(token: SpaceToken) -> crate::style::Px {
    crate::style::px(super::theme().space(token))
}

/// `token`'s radius in the current theme, in pixels.
pub fn radius(token: RadiusToken) -> f32 {
    super::theme().radius_of(token)
}

/// `token`'s step of the type scale in the current theme.
pub fn text_step(token: TextToken) -> TypeStep {
    super::theme().text_step(token)
}
