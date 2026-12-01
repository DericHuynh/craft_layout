//! Buttons, after GPUI-Kit's `button` module: [`Button`] with its variants
//! and sizes, [`ButtonGroup`] and [`Toggle`].

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::identified_component;
use crate::name::IdSpec;
use super::common::{Disableable, Selectable, Sizable, Size, styled_component};
use super::icon::{Glyph, Icon, IconKey, IconName};
use super::spinner::Spinner;
use crate::events::ClickEvent;
use crate::model::{IntoModel, Model};
use crate::style::{Color, StyleRefinement, Styled};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Prop, TextSource, View, button, constant, scoped, text};
use alloc::boxed::Box;

crate::open_enum! {
/// A button's color scheme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant in button_variant_views {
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

identified_component!(Button<'_> => id, Toggle<'_> => id);

/// A button, as GPUI-Kit's `Button`.
pub struct Button<'a> {
    id: Option<IdSpec>,
    label: Option<TextSource<'a>>,
    icon: Option<Glyph>,
    variant: ButtonVariant,
    outline: bool,
    size: Size,
    compact: bool,
    loading: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
    selected: Prop<'a, bool>,
    caret: bool,
    on_click: Option<Box<dyn Fn(&ClickEvent) + 'a>>,
    tooltip: Option<TextSource<'a>>,
    node_ref: Option<&'a NodeRef>,
    children: Vec<crate::view::Child<'a>>,
    style: StyleRefinement,
}

styled_component!(Button<'_>);

impl<'a> Button<'a> {
    pub fn new() -> Self {
        Self {
            id: None,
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

    /// An icon before the label: the kit's (`IconName`) or the app's
    /// (`impl IconKey`). Alone, it also names the button.
    pub fn icon(mut self, icon: impl IconKey) -> Self {
        self.icon = Some(Glyph::of(&icon));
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

    /// Text shown on hover; an icon-only button is also named by it.
    pub fn tooltip(mut self, tooltip: impl IntoText<'a>) -> Self {
        self.tooltip = Some(tooltip.into_text());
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
    type Layout = crate::view::Sequence;

    fn children_mut(&mut self) -> &mut Vec<crate::view::Child<'a>> {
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
        let icon_only = label.is_none() && children.is_empty() && icon.is_some();
        let look: &crate::recipe::Look = cx.alloc(cx.look::<crate::looks::Button>(&crate::looks::ButtonOptions { variant, outline, size, compact, icon_only }));
        // An icon-only button always has a name: its tooltip's, else its
        // icon's (`KitMessage::Icon`), so assistive technology can say what
        // it does.
        let spoken = if icon_only {
            match &tooltip {
                Some(tip) => Some(tip.borrow_owned()),
                None => icon.as_ref().map(|icon| icon.label.borrow_owned()),
            }
        } else {
            None
        };
        let mut root = button()
            .id_spec(id)
            .when_some(spoken, |root, name| root.aria_label(name))
            .aria_disabled(move || state.disabled.get())
            .look(look)
            .reactive(move |s| s.when(state.inert(), |s| s.refine_style(&look.disabled)).when(state.selected.get(), |s| s.refine_style(&look.selected)))
            .on_click(move |event| state.click(event));
        if let Some(node_ref) = node_ref {
            root = root.node_ref(node_ref);
        }
        let icon_size = crate::style::px(size.icon());
        let icon_path = icon.as_ref().map(|icon| (icon.path, icon.mirrored));
        root = root.child(crate::view::dynamic(move || {
            if state.loading.get() {
                Some(Spinner::new().size(icon_size).into_view())
            } else {
                icon_path.map(|(path, mirrored)| crate::view::icon_element(path, 2.0, false).mirrored_icon(mirrored).size(icon_size).into_view())
            }
        }));
        if let Some(label) = label {
            root = root.child(text(label).whitespace_no_wrap());
        }
        root = root.child_items(children);
        if caret {
            root = root.child(Icon::new(IconName::ChevronDown).size(icon_size).opacity(0.6));
        }
        let root = root.refine_style(&style);
        match tooltip {
            Some(tip) => super::tooltip::with_tooltip(root, tip.into_fixed()).into_view(),
            None => root.into_view(),
        }
        })
    }
}

/// Buttons joined into one control, as GPUI-Kit's `ButtonGroup`. Buttons
/// added with [`ButtonGroup::option`] stand for values of the app's type
/// `V`: the chosen one is a model, shown selected and set by a click.
pub struct ButtonGroup<'a, V = ()> {
    id: Option<IdSpec>,
    buttons: Vec<(Option<V>, Button<'a>)>,
    selected: Option<Model<'a, V>>,
    variant: Option<ButtonVariant>,
    outline: bool,
    size: Size,
    compact: bool,
    style: StyleRefinement,
}

impl<V> Styled for ButtonGroup<'_, V> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a, V: Clone + PartialEq + 'a> ButtonGroup<'a, V> {
    pub fn new() -> Self {
        Self { id: None, buttons: Vec::new(), selected: None, variant: None, outline: false, size: Size::Medium, compact: false, style: StyleRefinement::default() }
    }

    /// A button that stands for nothing: it only runs its own `on_click`.
    pub fn child(mut self, button: Button<'a>) -> Self {
        self.buttons.push((None, button));
        self
    }

    /// A button standing for `value`: selected while the group's value is
    /// it, and choosing it when clicked.
    pub fn option(mut self, value: V, button: Button<'a>) -> Self {
        self.buttons.push((Some(value), button));
        self
    }

    /// The chosen value: a signal it changes, a store field,
    /// `controlled(…)`, or read-only.
    pub fn selected(mut self, selected: impl IntoModel<'a, V>) -> Self {
        self.selected = Some(selected.into_model());
        self
    }

    /// An id: say that something refers to this group.
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self {
        self.id = Some(IdSpec::Key(crate::name::intern(&key)));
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
}

impl<V> Sizable for ButtonGroup<'_, V> {
    fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<'a, V: Clone + PartialEq + 'a> IntoView<'a> for ButtonGroup<'a, V> {
    fn into_view(self) -> View<'a> {
        let ButtonGroup { id, buttons, selected, variant, outline, size, compact, style } = self;
        scoped(move |cx| {
            let count = buttons.len();
            let selected = selected.map(|model| &*cx.alloc(model.mount(cx)));
            let buttons = buttons.into_iter().enumerate().map(|(index, (value, mut button))| {
                if let Some(variant) = variant {
                    button.variant = variant;
                }
                button.outline |= outline;
                button.compact |= compact;
                button.size = size;
                let (first, last) = (index == 0, index + 1 == count);
                if let (Some(value), Some(selected)) = (value, selected) {
                    let value: &V = cx.alloc(value);
                    let inner = button.on_click.take();
                    button = button.selected(move || selected.get() == *value).on_click(move |event| {
                        selected.set(value.clone());
                        if let Some(inner) = &inner {
                            inner(event);
                        }
                    });
                }
                (first, button.when(!first, |b| b.rounded_l_none()).when(!last, |b| b.rounded_r_none()))
            });
            // Each button after the first overlaps its neighbor's border.
            buttons.fold(row().items_center().id_spec(id), |row, (first, button)| row.item(button, |it| it.when(!first, |it| it.ml_neg_px()))).refine_style(&style).into_view()
        })
    }
}

/// A button that stays pressed while checked, as GPUI-Kit's `Toggle`.
pub struct Toggle<'a> {
    id: Option<IdSpec>,
    label: Option<TextSource<'a>>,
    icon: Option<Glyph>,
    checked: Model<'a, bool>,
    size: Size,
    outline: bool,
    style: StyleRefinement,
}

styled_component!(Toggle<'_>);

impl<'a> Toggle<'a> {
    pub fn new() -> Self {
        Self { id: None, label: None, icon: None, checked: Model::local(false), size: Size::Medium, outline: false, style: StyleRefinement::default() }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.label = Some(label.into_text());
        self
    }

    pub fn icon(mut self, icon: impl IconKey) -> Self {
        self.icon = Some(Glyph::of(&icon));
        self
    }

    /// Whether it is pressed: a signal it changes, a store field,
    /// `controlled(…)`, or read-only.
    pub fn checked(mut self, checked: impl IntoModel<'a, bool>) -> Self {
        self.checked = checked.into_model();
        self
    }

    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }
}

impl Default for Toggle<'_> {
    fn default() -> Self {
        Self::new()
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
        let Toggle { id, label, icon, checked, size, outline, style } = self;
        scoped(move |cx| {
            let checked = cx.alloc(checked.mount(cx));
            let mut button = Button::new().id_spec(id).ghost().with_size(size).selected(move || checked.get()).on_click(move |_| checked.set(!checked.get_untracked()));
            if outline {
                button = button.outline();
            }
            if icon.is_some() {
                button.icon = icon;
            }
            if let Some(label) = label {
                button = button.label(label);
            }
            button.refine_style(&style).into_view()
        })
    }
}
