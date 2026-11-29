//! Avatars, after GPUI-Kit's `avatar`: initials on a color derived from the
//! name, or an image placeholder.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::{Sizable, Size, styled_component};
use super::icon::{Icon, IconName};
use crate::style::{StyleRefinement, Styled, StyledExt, px, rgb};
use crate::view::{Text, IntoView, ParentElement, View, div, h_flex, text};

const COLORS: [u32; 8] = [0x3b82f6, 0x8b5cf6, 0xec4899, 0xf97316, 0x10b981, 0x06b6d4, 0xeab308, 0xef4444];

/// A round avatar, as GPUI-Kit's `Avatar`.
pub struct Avatar<'a> {
    name: Option<Text<'a>>,
    src: Option<Text<'a>>,
    size: Size,
    style: StyleRefinement,
}

styled_component!(Avatar<'_>);

impl<'a> Avatar<'a> {
    pub fn new() -> Self {
        Self { name: None, src: None, size: Size::Medium, style: StyleRefinement::default() }
    }

    /// The name, whose initials show without an image.
    pub fn name(mut self, name: impl Into<Text<'a>>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The image source. The headless renderer draws a placeholder.
    pub fn src(mut self, src: impl Into<Text<'a>>) -> Self {
        self.src = Some(src.into());
        self
    }

    pub(crate) fn initials(name: &str) -> String {
        name.split_whitespace().filter_map(|word| word.chars().next()).take(2).collect::<String>().to_uppercase()
    }
}

impl Default for Avatar<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl Sizable for Avatar<'_> {
    fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<'a> IntoView<'a> for Avatar<'a> {
    fn into_view(self) -> View<'a> {
        let side = match self.size {
            Size::XSmall => 20.0,
            Size::Small => 24.0,
            Size::Medium => 32.0,
            Size::Large => 48.0,
        };
        let name = self.name.unwrap_or_default();
        let hash = name.bytes().fold(7u32, |hash, byte| hash.wrapping_mul(31).wrapping_add(u32::from(byte)));
        let color = rgb(COLORS[(hash % COLORS.len() as u32) as usize]);
        let root = div().size(px(side)).flex_shrink_0().rounded_full().flex().items_center().justify_center().overflow_hidden().text_color(rgb(0xffffff)).font_semibold();
        let root = if name.is_empty() {
            root.bg(crate::theme::colors().muted).text_color(crate::theme::colors().muted_foreground).child(Icon::new(IconName::User).size(px(side * 0.55)))
        } else {
            root.bg(color).text_size(px(side * 0.4)).child(text(Avatar::initials(&name)))
        };
        root.refine_style(&self.style).into_view()
    }
}

/// Overlapping avatars, as GPUI-Kit's `AvatarGroup`.
pub struct AvatarGroup<'a> {
    avatars: Vec<Avatar<'a>>,
    limit: usize,
    size: Size,
    style: StyleRefinement,
}

styled_component!(AvatarGroup<'_>);

impl<'a> AvatarGroup<'a> {
    pub fn new() -> Self {
        Self { avatars: Vec::new(), limit: 5, size: Size::Medium, style: StyleRefinement::default() }
    }

    pub fn child(mut self, avatar: Avatar<'a>) -> Self {
        self.avatars.push(avatar);
        self
    }

    /// Show at most `limit` avatars and a `+n` count.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }
}

impl Default for AvatarGroup<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl Sizable for AvatarGroup<'_> {
    fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<'a> IntoView<'a> for AvatarGroup<'a> {
    fn into_view(self) -> View<'a> {
        let rest = self.avatars.len().saturating_sub(self.limit);
        let size = self.size;
        let ring = crate::theme::colors().background;
        let mut row = h_flex();
        for (index, avatar) in self.avatars.into_iter().take(self.limit).enumerate() {
            row = row.child(avatar.with_size(size).border_2().border_color(ring).when_first(index != 0, |a| a.ml_neg_2()));
        }
        if rest > 0 {
            row = row.child(Avatar::new().with_size(size).border_2().border_color(ring).ml_neg_2().bg(crate::theme::colors().muted).refine_style(&StyleRefinement::default()).with_label(format!("+{rest}")));
        }
        row.refine_style(&self.style).into_view()
    }
}

trait AvatarHelpers {
    fn when_first(self, apply: bool, f: impl FnOnce(Self) -> Self) -> Self
    where
        Self: Sized;
    fn with_label<'b>(self, label: String) -> View<'b>;
}

impl AvatarHelpers for Avatar<'_> {
    fn when_first(self, apply: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if apply { f(self) } else { self }
    }

    fn with_label<'b>(self, label: String) -> View<'b> {
        let side = match self.size {
            Size::XSmall => 20.0,
            Size::Small => 24.0,
            Size::Medium => 32.0,
            Size::Large => 48.0,
        };
        div()
            .size(px(side))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_medium()
            .text_color(crate::theme::colors().muted_foreground)
            .refine_style(&self.style)
            .child(text(label))
            .into_view()
    }
}
