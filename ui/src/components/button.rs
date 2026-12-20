//! A button's variants ([`ButtonVariant`]), for `rx::components::Button`
//! and the looks that draw it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;






use crate::style::{Color};
use crate::theme::colors;
use crate::open_enum;



/// A button's color scheme.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// The main action: the primary color.
    Primary,
    /// A plain action: the secondary color.
    #[default]
    Secondary,
    /// A destructive action: the danger color.
    Danger,
    /// The warning color.
    Warning,
    /// The success color.
    Success,
    /// The info color.
    Info,
    /// No background until hovered.
    Ghost,
    /// Link-colored text, no background.
    Link,
    /// Plain text, no background.
    Text,
}

impl ButtonVariant {
    /// Background, foreground, hover and active colors.
    pub(crate) fn colors(self) -> (Option<Color>, Color, Option<Color>, Option<Color>) {
        let c = colors();
        match self {
            ButtonVariant::Primary => (Some(c.primary), c.primary_foreground, Some(c.primary_hover), Some(c.primary_active)),
            ButtonVariant::Secondary => (Some(c.secondary), c.secondary_foreground, Some(c.secondary_hover), Some(c.secondary_active)),
            ButtonVariant::Danger => (Some(c.danger), c.danger_foreground, Some(c.danger.opacity(0.9)), Some(c.danger.opacity(0.8))),
            ButtonVariant::Warning => (Some(c.warning), c.warning_foreground, Some(c.warning.opacity(0.9)), Some(c.warning.opacity(0.8))),
            ButtonVariant::Success => (Some(c.success), c.success_foreground, Some(c.success.opacity(0.9)), Some(c.success.opacity(0.8))),
            ButtonVariant::Info => (Some(c.info), c.info_foreground, Some(c.info.opacity(0.9)), Some(c.info.opacity(0.8))),
            ButtonVariant::Ghost => (None, c.foreground, Some(c.accent), Some(c.accent.opacity(0.8))),
            ButtonVariant::Link => (None, c.link, None, None),
            ButtonVariant::Text => (None, c.foreground, None, None),
        }
    }
}
