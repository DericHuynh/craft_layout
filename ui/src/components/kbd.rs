//! Key chips, after GPUI-Kit's `kbd`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::style::{StyleRefinement, Styled};
use crate::keymap::Shortcut;
use crate::view::{Text, IntoView, ParentElement, View, text};

/// Key caps: a [`Shortcut`] drawn as symbols (`⌘⇧P`), or a free label
/// for hints that are not one keystroke (`←→`).
pub struct Kbd<'a> {
    keys: Text<'a>,
    style: StyleRefinement,
}

styled_component!(Kbd<'_>);

impl<'a> Kbd<'a> {
    /// `shortcut` as key caps.
    pub fn new(shortcut: Shortcut) -> Self {
        Self { keys: Text::Owned(shortcut.symbols()), style: StyleRefinement::default() }
    }

    /// Caps showing `label` as it is.
    pub fn label(label: impl Into<Text<'a>>) -> Self {
        Self { keys: label.into(), style: StyleRefinement::default() }
    }
}

impl<'a> IntoView<'a> for Kbd<'a> {
    fn into_view(self) -> View<'a> {
        let (keys, style) = (self.keys, self.style);
        crate::view::scoped(move |cx| row().items_center().look(&cx.look::<crate::looks::Kbd>(&())).child(text(keys).whitespace_no_wrap()).refine_style(&style).into_view())
    }
}
