//! Tabs, after GPUI-Kit's `Tab` and `TabBar`: one stop in the Tab order
//! (the selected tab); Left and Right move between the enabled tabs, Home
//! and End to the ends, and moving selects.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::{Disableable, styled_component};
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::events::Key;
use crate::reactive::untrack;
use crate::style::{StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Prop, Text, TextSource, View, constant, div, h_flex, scoped, text};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// How a tab bar looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabVariant {
    /// A line under the selected tab.
    #[default]
    Underline,
    /// Rounded pills; the selected one filled.
    Pill,
    /// A track holding the tabs; the selected one raised.
    Segmented,
    /// Outlined tabs.
    Outline,
}

/// One tab.
pub struct Tab<'a> {
    label: Option<TextSource<'a>>,
    accessibility_label: Option<Text<'a>>,
    icon: Option<IconName>,
    disabled: bool,
    on_click: Option<Box<dyn Fn() + 'a>>,
}

impl<'a> Tab<'a> {
    pub fn new() -> Self {
        Self { label: None, accessibility_label: None, icon: None, disabled: false, on_click: None }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.label = Some(label.into_text());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The name assistive technology reads; the label by default.
    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// Called when it is clicked, unless the bar has its own `on_click`.
    pub fn on_click(mut self, on_click: impl Fn() + 'a) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

impl Default for Tab<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Disableable<'a> for Tab<'a> {
    /// A disabled tab can't be selected; it is not reactive.
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = untrack(|| disabled.into_prop().get());
        self
    }
}

/// A row of tabs, one of them selected.
pub struct TabBar<'a> {
    id: Text<'a>,
    tabs: Vec<Tab<'a>>,
    selected: Prop<'a, usize>,
    on_click: Option<Box<dyn Fn(usize) + 'a>>,
    variant: TabVariant,
    prefix: Option<View<'a>>,
    suffix: Option<View<'a>>,
    style: StyleRefinement,
}

styled_component!(TabBar<'_>);

impl<'a> TabBar<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { id: id.into(), tabs: Vec::new(), selected: constant(0), on_click: None, variant: TabVariant::Underline, prefix: None, suffix: None, style: StyleRefinement::default() }
    }

    pub fn child(mut self, tab: Tab<'a>) -> Self {
        self.tabs.push(tab);
        self
    }

    pub fn children(mut self, tabs: impl IntoIterator<Item = Tab<'a>>) -> Self {
        self.tabs.extend(tabs);
        self
    }

    pub fn selected_index(mut self, selected: impl IntoProp<'a, usize>) -> Self {
        self.selected = selected.into_prop();
        self
    }

    /// Called with the index of the tab chosen. It replaces the tabs' own
    /// `on_click`.
    pub fn on_click(mut self, on_click: impl Fn(usize) + 'a) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }

    pub fn with_variant(mut self, variant: TabVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn pill(self) -> Self {
        self.with_variant(TabVariant::Pill)
    }

    pub fn segmented(self) -> Self {
        self.with_variant(TabVariant::Segmented)
    }

    pub fn outline(self) -> Self {
        self.with_variant(TabVariant::Outline)
    }

    /// Content before the tabs.
    pub fn prefix(mut self, prefix: impl IntoView<'a>) -> Self {
        self.prefix = Some(prefix.into_view());
        self
    }

    /// Content after the tabs.
    pub fn suffix(mut self, suffix: impl IntoView<'a>) -> Self {
        self.suffix = Some(suffix.into_view());
        self
    }
}

struct BarState<'a> {
    selected: Prop<'a, usize>,
    on_click: Option<Box<dyn Fn(usize) + 'a>>,
    tab_clicks: Vec<Option<Box<dyn Fn() + 'a>>>,
    disabled: Vec<bool>,
    refs: Vec<&'a NodeRef>,
}

impl BarState<'_> {
    /// Choose tab `index`: the bar's callback, or else the tab's.
    fn choose(&self, index: usize) {
        if self.disabled.get(index).copied().unwrap_or(true) {
            return;
        }
        match (&self.on_click, self.tab_clicks.get(index)) {
            (Some(on_click), _) => on_click(index),
            (None, Some(Some(on_click))) => on_click(),
            _ => {}
        }
    }

    /// The next enabled tab from `from` in `step` direction, wrapping.
    fn next_enabled(&self, from: usize, step: isize) -> Option<usize> {
        let count = self.disabled.len() as isize;
        (1..=count).map(|i| (from as isize + step * i).rem_euclid(count) as usize).find(|&i| !self.disabled[i])
    }

    /// Focus tab `index` and choose it.
    fn move_to(&self, index: usize) {
        if let Some(el) = untrack(|| self.refs[index].get()) {
            el.focus();
        }
        self.choose(index);
    }
}

impl<'a> IntoView<'a> for TabBar<'a> {
    fn into_view(self) -> View<'a> {
        let TabBar { id, tabs, selected, on_click, variant, prefix, suffix, style } = self;
        scoped(move |cx| {
            let mut labels = Vec::new();
            let mut tab_clicks = Vec::new();
            let mut disabled = Vec::new();
            let mut refs = Vec::new();
            for tab in tabs {
                labels.push((tab.label, tab.accessibility_label, tab.icon));
                tab_clicks.push(tab.on_click);
                disabled.push(tab.disabled);
                refs.push(cx.node_ref());
            }
            let state = cx.alloc(BarState { selected, on_click, tab_clicks, disabled, refs });
            let tabs = labels.into_iter().enumerate().map(move |(index, (label, accessibility_label, icon))| {
                let is_selected = move || state.selected.get() == index;
                let off = state.disabled[index];
                h_flex()
                    .role(Role::Tab)
                    .node_ref(state.refs[index])
                    .selected_state(is_selected)
                    .when(off, |tab| tab.aria_disabled(true).opacity(0.5).cursor_not_allowed())
                    .when(!off, |tab| tab.focusable().cursor_pointer())
                    // The selected tab is the bar's one Tab stop.
                    .tab_stop(is_selected)
                    .when_some(accessibility_label, |tab, name| tab.aria_label(name))
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .flex_shrink_0()
                    .reactive(move |s| tab_style(s, variant, is_selected()))
                    .on_click(move |_| state.choose(index))
                    .when_some(icon, |tab, icon| tab.child(Icon::new(icon)))
                    .when_some(label, |tab, label| tab.child(text(label)))
            });
            let list = h_flex()
                .role(Role::TabList)
                .items_center()
                .when(variant == TabVariant::Segmented, |list| list.p_1().gap_1().rounded_lg().bg(colors().muted))
                .when(variant == TabVariant::Pill || variant == TabVariant::Outline, |list| list.gap_1())
                .on_key_down(move |event| {
                    let count = state.disabled.len();
                    if count == 0 {
                        return;
                    }
                    let current = untrack(|| state.selected.get()).min(count - 1);
                    let next = match event.key {
                        Key::Left => state.next_enabled(current, -1),
                        Key::Right => state.next_enabled(current, 1),
                        Key::Home => state.next_enabled(count - 1, 1),
                        Key::End => state.next_enabled(0, -1),
                        _ => return,
                    };
                    if let Some(next) = next {
                        state.move_to(next);
                    }
                    event.stop_propagation();
                })
                .children(tabs);
            h_flex()
                .id(id)
                .items_center()
                .gap_2()
                .when(variant == TabVariant::Underline, |bar| bar.border_b_1().border_color(colors().border))
                .when_some(prefix, |bar, prefix| bar.child(prefix))
                .child(list)
                .when_some(suffix, |bar, suffix| bar.child(div().ml_auto().child(suffix)))
                .refine_style(&style)
                .into_view()
        })
    }
}

fn tab_style(s: StyleRefinement, variant: TabVariant, selected: bool) -> StyleRefinement {
    let c = colors();
    match (variant, selected) {
        (TabVariant::Underline, true) => s.text_color(c.foreground).border_b_2().border_color(c.primary).font_medium(),
        (TabVariant::Underline, false) => s.text_color(c.muted_foreground).border_b_2().border_color(crate::style::Color::Fixed(crate::style::Rgba::TRANSPARENT)),
        (TabVariant::Pill, true) => s.rounded_full().bg(c.primary).text_color(c.primary_foreground),
        (TabVariant::Pill, false) => s.rounded_full().text_color(c.muted_foreground),
        (TabVariant::Segmented, true) => s.h_7().rounded_md().bg(c.background).shadow_xs().text_color(c.foreground),
        (TabVariant::Segmented, false) => s.h_7().rounded_md().text_color(c.muted_foreground),
        (TabVariant::Outline, true) => s.rounded_md().border_1().border_color(c.border).bg(c.background).text_color(c.foreground),
        (TabVariant::Outline, false) => s.rounded_md().border_1().border_color(crate::style::Color::Fixed(crate::style::Rgba::TRANSPARENT)).text_color(c.muted_foreground),
    }
}
