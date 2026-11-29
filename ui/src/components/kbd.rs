//! Key chips, after GPUI-Kit's `kbd`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::style::{StyleRefinement, Styled};
use crate::theme::colors;
use crate::view::{Text, IntoView, ParentElement, View, h_flex, text};

/// A keystroke such as `"cmd-shift-p"`, drawn as key caps.
pub struct Kbd<'a> {
    keys: Text<'a>,
    style: StyleRefinement,
}

styled_component!(Kbd<'_>);

impl<'a> Kbd<'a> {
    pub fn new(keys: impl Into<Text<'a>>) -> Self {
        Self { keys: keys.into(), style: StyleRefinement::default() }
    }

    /// The keystroke as symbols: `cmd-shift-p` is `⌘⇧P`.
    pub fn symbols(keys: &str) -> String {
        const SYMBOLS: &[(&[&str], &str)] = &[
            (&["cmd", "super", "platform"], "⌘"),
            (&["ctrl", "control"], "⌃"),
            (&["alt", "option"], "⌥"),
            (&["shift"], "⇧"),
            (&["enter"], "↵"),
            (&["escape", "esc"], "Esc"),
            (&["backspace"], "⌫"),
            (&["tab"], "⇥"),
            (&["space"], "Space"),
            (&["up"], "↑"),
            (&["down"], "↓"),
            (&["left"], "←"),
            (&["right"], "→"),
        ];
        // One allocation: names match in place, symbols are borrowed.
        let mut out = String::with_capacity(keys.len());
        for key in keys.split('-') {
            match SYMBOLS.iter().find(|(names, _)| names.iter().any(|name| key.eq_ignore_ascii_case(name))) {
                Some((_, symbol)) => out.push_str(symbol),
                None => out.extend(key.chars().flat_map(char::to_uppercase)),
            }
        }
        out
    }
}

impl<'a> IntoView<'a> for Kbd<'a> {
    fn into_view(self) -> View<'a> {
        h_flex()
            .px_1()
            .h_5()
            .min_w_5()
            .justify_center()
            .rounded_sm()
            .border_1()
            .border_color(colors().border)
            .bg(colors().muted)
            .text_color(colors().muted_foreground)
            .text_xs()
            .child(text(Kbd::symbols(&self.keys)).whitespace_nowrap())
            .refine_style(&self.style)
            .into_view()
    }
}
