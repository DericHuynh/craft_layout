//! Buttons, after GPUI-Kit's `button` module: [`Button`] with its variants
//! and sizes, [`ButtonGroup`] and [`Toggle`].

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::{Disableable, Selectable, Sizable, Size, styled_component};
use super::icon::{Icon, IconName};
use super::spinner::Spinner;
use crate::events::ClickEvent;
use crate::style::{Color, StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Prop, Text, TextSource, View, button, constant, h_flex, scoped, text};
use alloc::boxed::Box;

/// A button's color scheme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    #[default]
    Secondary,
    Danger,
    Warning,
    Success,
    Info,
    Ghost,
    Link,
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

/// A button, as GPUI-Kit's `Button`.
pub struct Button<'a> {
    id: Text<'a>,
    label: Option<TextSource<'a>>,
    icon: Option<IconName>,
    variant: ButtonVariant,
    outline: bool,
    size: Size,
    compact: bool,
    loading: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
    selected: Prop<'a, bool>,
    caret: bool,
    on_click: Option<Box<dyn Fn(&ClickEvent) + 'a>>,
    tooltip: Option<Text<'a>>,
    node_ref: Option<&'a NodeRef>,
    children: Vec<View<'a>>,
    style: StyleRefinement,
}

styled_component!(Button<'_>);

impl<'a> Button<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            variant: ButtonVariant::Secondary,
            outline: false,
            size: Size::Medium,
            compact: false,
            loading: constant(false),
            disabled: constant(false),
            selected: constant(false),
            caret: false,
            on_click: None,
            tooltip: None,
            node_ref: None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.label = Some(label.into_text());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn with_variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn primary(self) -> Self {
        self.with_variant(ButtonVariant::Primary)
    }

    pub fn secondary(self) -> Self {
        self.with_variant(ButtonVariant::Secondary)
    }

    pub fn danger(self) -> Self {
        self.with_variant(ButtonVariant::Danger)
    }

    pub fn warning(self) -> Self {
        self.with_variant(ButtonVariant::Warning)
    }

    pub fn success(self) -> Self {
        self.with_variant(ButtonVariant::Success)
    }

    pub fn info(self) -> Self {
        self.with_variant(ButtonVariant::Info)
    }

    pub fn ghost(self) -> Self {
        self.with_variant(ButtonVariant::Ghost)
    }

    pub fn link(self) -> Self {
        self.with_variant(ButtonVariant::Link)
    }

    pub fn text(self) -> Self {
        self.with_variant(ButtonVariant::Text)
    }

    /// A border in the variant's color and no fill.
    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    /// Less horizontal padding.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Show a spinner and ignore clicks while true.
    pub fn loading(mut self, loading: impl IntoProp<'a, bool>) -> Self {
        self.loading = loading.into_prop();
        self
    }

    /// Show a chevron after the label, as for a menu trigger.
    pub fn dropdown_caret(mut self, caret: bool) -> Self {
        self.caret = caret;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent) + 'a) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<Text<'a>>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// Store the mounted button, to anchor a popover or menu to it.
    pub fn node_ref(mut self, node_ref: &'a NodeRef) -> Self {
        self.node_ref = Some(node_ref);
        self
    }
}

impl Sizable for Button<'_> {
    fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<'a> Disableable<'a> for Button<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

impl<'a> Selectable<'a> for Button<'a> {
    fn selected(mut self, selected: impl IntoProp<'a, bool>) -> Self {
        self.selected = selected.into_prop();
        self
    }
}

impl<'a> ParentElement<'a> for Button<'a> {
    fn children_mut(&mut self) -> &mut Vec<View<'a>> {
        &mut self.children
    }
}

/// What a mounted button's closures share, kept once in its scope.
struct ButtonState<'a> {
    loading: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
    selected: Prop<'a, bool>,
    on_click: Option<Box<dyn Fn(&ClickEvent) + 'a>>,
}

impl ButtonState<'_> {
    fn inert(&self) -> bool {
        self.loading.get() || self.disabled.get()
    }

    fn click(&self, event: &ClickEvent) {
        if !self.inert()
            && let Some(click) = &self.on_click
        {
            click(event);
        }
    }
}

impl<'a> IntoView<'a> for Button<'a> {
    fn into_view(self) -> View<'a> {
        let Button { id, label, icon, variant, outline, size, compact, loading, disabled, selected, caret, on_click, tooltip, node_ref, children, style } = self;
        scoped(move |cx| {
        let state = cx.alloc(ButtonState { loading, disabled, selected, on_click });
        let (bg, fg, hover, active) = variant.colors();
        let border = colors().border;
        let icon_only = label.is_none() && children.is_empty() && icon.is_some();
        let (text_size, leading) = size.text();
        let padding = if compact || icon_only { 4.0 } else { size.padding_x() };
        let height = size.height();
        // An icon-only button is named by its tooltip, else its icon, so
        // assistive technology can say what it does.
        let spoken = if icon_only {
            tooltip.clone().or_else(|| icon.map(|icon| {
                let name = alloc::format!("{icon:?}");
                let mut words = String::new();
                for (i, c) in name.chars().enumerate() {
                    if c.is_uppercase() && i > 0 {
                        words.push(' ');
                    }
                    words.push(if i > 0 { c.to_ascii_lowercase() } else { c });
                }
                Text::Owned(words)
            }))
        } else {
            None
        };
        let mut root = button()
            .id(id)
            .when_some(spoken, |root, name| root.aria_label(name))
            .aria_disabled(move || state.disabled.get())
            .h_flex()
            .justify_center()
            .gap_1p5()
            .h(crate::style::px(height))
            .px(crate::style::px(padding))
            .rounded_theme()
            .text_size(crate::style::px(text_size))
            .line_height(crate::style::px(leading))
            .font_medium()
            .text_color(fg)
            .when(icon_only, |s| s.w(crate::style::px(height)).px_0())
            .when(variant == ButtonVariant::Text || variant == ButtonVariant::Link, |s| s.px_0().h_auto())
            .when(!outline, |s| s.when_some(bg, |s, bg| s.bg(bg)))
            .when(outline, |s| s.border_1().border_color(border))
            .when(variant == ButtonVariant::Secondary && !outline, |s| s.shadow_xs())
            .hover(|s| match (variant, hover) {
                (ButtonVariant::Link, _) => s.underline(),
                (_, Some(hover)) if !outline => s.bg(hover),
                (_, _) if outline => s.bg(colors().accent),
                _ => s,
            })
            .active(|s| match active {
                Some(active) if !outline => s.bg(active),
                _ => s,
            })
            .reactive(move |s| s.when(state.inert(), |s| s.opacity(0.5).cursor_not_allowed()).when(state.selected.get(), |s| s.when_some(active, |s, active| s.bg(active))))
            .on_click(move |event| state.click(event));
        if let Some(node_ref) = node_ref {
            root = root.node_ref(node_ref);
        }
        let icon_size = crate::style::px(size.icon());
        root = root.child(crate::view::dynamic(move || {
            if state.loading.get() {
                Some(Spinner::new().size(icon_size).into_view())
            } else {
                icon.map(|icon| Icon::new(icon).size(icon_size).into_view())
            }
        }));
        if let Some(label) = label {
            root = root.child(text(label).whitespace_nowrap());
        }
        root = root.children(children);
        if caret {
            root = root.child(Icon::new(IconName::ChevronDown).size(icon_size).opacity(0.6));
        }
        let root = root.refine_style(&style);
        match tooltip {
            Some(tip) => super::tooltip::with_tooltip(root, tip).into_view(),
            None => root.into_view(),
        }
        })
    }
}

/// Buttons joined into one control, as GPUI-Kit's `ButtonGroup`. With
/// `multiple`, several can be selected.
pub struct ButtonGroup<'a> {
    id: Text<'a>,
    buttons: Vec<Button<'a>>,
    variant: Option<ButtonVariant>,
    outline: bool,
    size: Size,
    compact: bool,
    on_click: Option<Box<dyn Fn(usize) + 'a>>,
    style: StyleRefinement,
}

styled_component!(ButtonGroup<'_>);

impl<'a> ButtonGroup<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { id: id.into(), buttons: Vec::new(), variant: None, outline: false, size: Size::Medium, compact: false, on_click: None, style: StyleRefinement::default() }
    }

    /// A button; `selected` marks it as chosen.
    pub fn child(mut self, button: Button<'a>) -> Self {
        self.buttons.push(button);
        self
    }

    pub fn primary(mut self) -> Self {
        self.variant = Some(ButtonVariant::Primary);
        self
    }

    pub fn ghost(mut self) -> Self {
        self.variant = Some(ButtonVariant::Ghost);
        self
    }

    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Called with the clicked button's index.
    pub fn on_click(mut self, handler: impl Fn(usize) + 'a) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl Sizable for ButtonGroup<'_> {
    fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<'a> IntoView<'a> for ButtonGroup<'a> {
    fn into_view(self) -> View<'a> {
        let ButtonGroup { id, buttons, variant, outline, size, compact, on_click, style } = self;
        scoped(move |cx| {
        let count = buttons.len();
        let on_click = cx.alloc(on_click);
        let (this_variant, this_outline, this_compact, this_size) = (variant, outline, compact, size);
        let buttons = buttons.into_iter().enumerate().map(|(index, mut button)| {
            if let Some(variant) = this_variant {
                button.variant = variant;
            }
            button.outline |= this_outline;
            button.compact |= this_compact;
            button.size = this_size;
            let first = index == 0;
            let last = index + 1 == count;
            let inner = button.on_click.take();
            button
                .on_click(move |event| {
                    if let Some(inner) = &inner {
                        inner(event);
                    }
                    if let Some(handler) = on_click {
                        handler(index);
                    }
                })
                .when(!first, |b| b.rounded_l_none().ml_neg_px())
                .when(!last, |b| b.rounded_r_none())
        });
        h_flex().id(id).children(buttons.collect::<Vec<_>>()).refine_style(&style).into_view()
        })
    }
}

/// A button that stays pressed while checked, as GPUI-Kit's `Toggle`.
pub struct Toggle<'a> {
    id: Text<'a>,
    label: Option<TextSource<'a>>,
    icon: Option<IconName>,
    checked: Prop<'a, bool>,
    size: Size,
    outline: bool,
    on_click: Option<Box<dyn Fn(bool) + 'a>>,
    style: StyleRefinement,
}

styled_component!(Toggle<'_>);

impl<'a> Toggle<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { id: id.into(), label: None, icon: None, checked: constant(false), size: Size::Medium, outline: false, on_click: None, style: StyleRefinement::default() }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.label = Some(label.into_text());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn checked(mut self, checked: impl IntoProp<'a, bool>) -> Self {
        self.checked = checked.into_prop();
        self
    }

    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    /// Called with the new checked state.
    pub fn on_click(mut self, handler: impl Fn(bool) + 'a) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl Sizable for Toggle<'_> {
    fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<'a> IntoView<'a> for Toggle<'a> {
    fn into_view(self) -> View<'a> {
        let Toggle { id, label, icon, checked, size, outline, on_click, style } = self;
        scoped(move |cx| {
            let (checked, handler) = (cx.alloc(checked), cx.alloc(on_click));
            let mut button = Button::new(id).ghost().with_size(size).selected(move || checked.get()).on_click(move |_| {
                if let Some(handler) = handler {
                    handler(!crate::reactive::untrack(|| checked.get()));
                }
            });
            if outline {
                button = button.outline();
            }
            if let Some(icon) = icon {
                button = button.icon(icon);
            }
            if let Some(label) = label {
                button = button.label(label);
            }
            button.refine_style(&style).into_view()
        })
    }
}
