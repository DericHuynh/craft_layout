//! Tabs, after GPUI-Kit's `Tab` and `TabBar`: one stop in the Tab order
//! (the selected tab); Left and Right move between the enabled tabs, Home
//! and End to the ends, and moving selects.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::name::IdSpec;
use super::common::Disableable;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::reactive::untrack;
use crate::events::ClickEvent;
use crate::looks::{TabPart, TabsOptions};
use crate::model::{Bound, IntoModel, Model};
use crate::style::{StyleRefinement, Styled};
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Text, TextSource, View, scoped, text};
use alloc::boxed::Box;
use alloc::vec::Vec;

crate::open_enum! {
/// How a tab bar looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabVariant in tab_variant_views {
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
}

/// One tab: the value it selects, and how it reads.
pub struct Tab<'a, V> {
    value: V,
    label: Option<TextSource<'a>>,
    accessibility_label: Option<Text<'a>>,
    icon: Option<IconName>,
    disabled: bool,
    on_click: Option<Box<dyn Fn(&ClickEvent) + 'a>>,
}

impl<'a, V> Tab<'a, V> {
    /// The tab selecting `value`.
    pub fn new(value: V) -> Self {
        Self { value, label: None, accessibility_label: None, icon: None, disabled: false, on_click: None }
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

    /// Called when it is activated (after the bar selects it).
    pub fn on_click(mut self, on_click: impl Fn(&ClickEvent) + 'a) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

impl<'a, V> Disableable<'a> for Tab<'a, V> {
    /// A disabled tab can't be selected; it is not reactive.
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = untrack(|| disabled.into_prop().get());
        self
    }
}

/// A row of tabs, one of them selected: tabs select values of the app's
/// type `V` (an enum, matched exhaustively by the content it switches),
/// and the selected value is a model.
pub struct TabBar<'a, V> {
    id: Option<IdSpec>,
    tabs: Vec<Tab<'a, V>>,
    selected: Option<Model<'a, V>>,
    variant: TabVariant,
    prefix: Option<View<'a>>,
    suffix: Option<View<'a>>,
    style: StyleRefinement,
}

impl<V> Styled for TabBar<'_, V> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a, V: Clone + PartialEq + 'a> TabBar<'a, V> {
    pub fn new() -> Self {
        Self { id: None, tabs: Vec::new(), selected: None, variant: TabVariant::Underline, prefix: None, suffix: None, style: StyleRefinement::default() }
    }

    pub fn child(mut self, tab: Tab<'a, V>) -> Self {
        self.tabs.push(tab);
        self
    }

    pub fn children(mut self, tabs: impl IntoIterator<Item = Tab<'a, V>>) -> Self {
        self.tabs.extend(tabs);
        self
    }

    /// The selected tab's value: a signal it changes, a store field,
    /// `controlled(…)`, or read-only. Without one, the bar keeps its own,
    /// starting at the first tab.
    pub fn selected(mut self, selected: impl IntoModel<'a, V>) -> Self {
        self.selected = Some(selected.into_model());
        self
    }

    /// An id: say that something refers to this bar.
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self {
        self.id = Some(IdSpec::Key(crate::name::intern(&key)));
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

impl<'a, V: Clone + PartialEq + 'a> Default for TabBar<'a, V> {
    fn default() -> Self {
        Self::new()
    }
}

struct BarState<'c, V> {
    values: Vec<V>,
    selected: Bound<'c, V>,
    tab_clicks: Vec<Option<Box<dyn Fn(&ClickEvent) + 'c>>>,
    disabled: Vec<bool>,
    refs: Vec<&'c NodeRef>,
}

impl<V: Clone + PartialEq> BarState<'_, V> {
    /// The selected tab's index (the first if the value is none of them).
    fn index(&self) -> usize {
        let selected = self.selected.get();
        self.values.iter().position(|value| *value == selected).unwrap_or(0)
    }

    /// Select tab `index`, then let it hear its click.
    fn choose(&self, index: usize, event: Option<&ClickEvent>) {
        if self.disabled.get(index).copied().unwrap_or(true) {
            return;
        }
        self.selected.set(self.values[index].clone());
        if let (Some(event), Some(Some(on_click))) = (event, self.tab_clicks.get(index)) {
            on_click(event);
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
        self.choose(index, None);
    }
}

impl<'a, V: Clone + PartialEq + 'a> IntoView<'a> for TabBar<'a, V> {
    fn into_view(self) -> View<'a> {
        let TabBar { id, tabs, selected, variant, prefix, suffix, style } = self;
        scoped(move |cx| {
            let mut labels = Vec::new();
            let mut values = Vec::new();
            let mut tab_clicks = Vec::new();
            let mut disabled = Vec::new();
            let mut refs = Vec::new();
            for tab in tabs {
                labels.push((tab.label, tab.accessibility_label, tab.icon));
                values.push(tab.value);
                tab_clicks.push(tab.on_click);
                disabled.push(tab.disabled);
                refs.push(cx.node_ref());
            }
            let selected = match selected {
                Some(model) => model,
                None => Model::local(values.first().cloned().expect("a tab bar has a tab when it has no model")),
            };
            let state = cx.alloc(BarState { values, selected: selected.mount(cx), tab_clicks, disabled, refs });
            let look = |part| cx.look::<crate::looks::Tabs>(&TabsOptions { variant, part });
            let tab_look: &crate::recipe::Look = cx.alloc(look(TabPart::Tab));
            let tabs = labels.into_iter().enumerate().map(move |(index, (label, accessibility_label, icon))| {
                let is_selected = move || state.index() == index;
                let off = state.disabled[index];
                row().items_center()
                    .role(Role::Tab)
                    .node_ref(state.refs[index])
                    .selected_state(is_selected)
                    .when(off, |tab| tab.aria_disabled(true).refine_style(&tab_look.disabled))
                    .when(!off, |tab| tab.focusable().cursor_pointer())
                    // The selected tab is the bar's one Tab stop.
                    .tab_stop(is_selected)
                    .when_some(accessibility_label, |tab, name| tab.aria_label(name))
                    .look(tab_look)
                    .reactive(move |s| if is_selected() { s.refine_style(&tab_look.selected) } else { s })
                    .on_click(move |event| state.choose(index, Some(event)))
                    .when_some(icon, |tab, icon| tab.child(Icon::new(icon)))
                    .when_some(label, |tab, label| tab.child(text(label)))
            });
            // Tabs keep their size when the bar is narrow: it scrolls.
            let list = tabs.fold(row().items_center(), |list, tab| list.item(tab, |it| it.flex_shrink_0()))
                .role(Role::TabList)
                .look(&look(TabPart::List))
                .on_key_down(move |event| {
                    let count = state.disabled.len();
                    if count == 0 {
                        return;
                    }
                    let current = untrack(|| state.index()).min(count - 1);
                    let next = match event.kit_action() {
                        Some(crate::keymap::KitAction::Left) => state.next_enabled(current, -1),
                        Some(crate::keymap::KitAction::Right) => state.next_enabled(current, 1),
                        Some(crate::keymap::KitAction::First) => state.next_enabled(count - 1, 1),
                        Some(crate::keymap::KitAction::Last) => state.next_enabled(0, -1),
                        _ => return,
                    };
                    if let Some(next) = next {
                        state.move_to(next);
                    }
                    event.stop_propagation();
                });
            row().items_center()
                .id_spec(id)
                .look(&look(TabPart::Bar))
                .when_some(prefix, |bar, prefix| bar.child(prefix))
                .child(list)
                .when_some(suffix, |bar, suffix| bar.item(column().child(suffix), |it| it.ml_auto()))
                .refine_style(&style)
                .into_view()
        })
    }
}
