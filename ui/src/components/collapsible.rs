//! Content that opens and closes, after GPUI-Kit's `Collapsible` and
//! `Accordion`. Closed content is unmounted: its state goes with it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::name::IdSpec;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::reactive::Scope;
use crate::looks::AccordionPart;
use crate::model::{Bound, IntoModel, Model};
use crate::style::{StyleRefinement, Styled};
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, TextSource, View, dynamic, scoped, show, text};
use alloc::boxed::Box;
use alloc::vec::Vec;

type Content<'a> = Box<dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a>;


/// A trigger and the content it shows while `open`.
pub struct Collapsible<'a> {
    open: Model<'a, bool>,
    trigger: Option<View<'a>>,
    content: Option<Content<'a>>,
    style: StyleRefinement,
}

styled_component!(Collapsible<'_>);

impl<'a> Collapsible<'a> {
    pub fn new() -> Self {
        Self { open: Model::local(false), trigger: None, content: None, style: StyleRefinement::default() }
    }

    /// Whether the content is shown: a value or a signal.
    /// Whether it is open: whatever the trigger changes (a signal, a store
    /// field, `controlled(…)`), or read-only.
    pub fn open(mut self, open: impl IntoModel<'a, bool>) -> Self {
        self.open = open.into_model();
        self
    }

    /// Always shown, above the content.
    pub fn trigger(mut self, trigger: impl IntoView<'a>) -> Self {
        self.trigger = Some(trigger.into_view());
        self
    }

    /// Made when it opens and dropped when it closes.
    pub fn content(mut self, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.content = Some(Box::new(content));
        self
    }
}

impl Default for Collapsible<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for Collapsible<'a> {
    fn into_view(self) -> View<'a> {
        let Collapsible { open, trigger, content, style } = self;
        scoped(move |cx| {
            let open = cx.alloc(open.mount(cx));
            let content = cx.alloc(content);
            column()
                // The trigger keeps its own width; the content takes the row.
                .when_some(trigger, |column, trigger| column.child(row().items_center().child(trigger)))
                .child(show(move || open.get(), move |inner| content.as_ref().map_or_else(View::empty, |content| content(inner.nest(cx)))))
                .refine_style(&style)
                .into_view()
        })
    }
}

/// One section of an [`Accordion`]: the value it stands for, its header
/// and its content.
pub struct AccordionItem<'a, V> {
    value: V,
    title: Option<TextSource<'a>>,
    icon: Option<IconName>,
    disabled: bool,
    content: Option<Content<'a>>,
}

impl<'a, V> AccordionItem<'a, V> {
    pub fn title(mut self, title: impl IntoText<'a>) -> Self {
        self.title = Some(title.into_text());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn content(mut self, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.content = Some(Box::new(content));
        self
    }
}

/// Sections whose headers open and close them, one per value of the app's
/// type `V`; which are open is a model (`Vec<V>`). Unless `multiple`,
/// opening one closes the others.
pub struct Accordion<'a, V> {
    id: Option<IdSpec>,
    items: Vec<AccordionItem<'a, V>>,
    open: Model<'a, Vec<V>>,
    multiple: bool,
    bordered: bool,
    style: StyleRefinement,
}

impl<V> Styled for Accordion<'_, V> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a, V: Clone + PartialEq + 'a> Accordion<'a, V> {
    pub fn new() -> Self {
        Self { id: None, items: Vec::new(), open: Model::local(Vec::new()), multiple: false, bordered: true, style: StyleRefinement::default() }
    }

    /// Add the section for `value`, built from a fresh item.
    pub fn item(mut self, value: V, build: impl FnOnce(AccordionItem<'a, V>) -> AccordionItem<'a, V>) -> Self {
        self.items.push(build(AccordionItem { value, title: None, icon: None, disabled: false, content: None }));
        self
    }

    /// The open sections' values: a signal it changes, a store field,
    /// `controlled(…)`, or read-only. Without one, it keeps its own (all
    /// closed).
    pub fn open(mut self, open: impl IntoModel<'a, Vec<V>>) -> Self {
        self.open = open.into_model();
        self
    }

    /// Whether several sections can be open at once.
    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// An id: say that something refers to this accordion.
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self {
        self.id = Some(IdSpec::Key(crate::name::intern(&key)));
        self
    }
}

impl<'a, V: Clone + PartialEq + 'a> Default for Accordion<'a, V> {
    fn default() -> Self {
        Self::new()
    }
}

struct AccordionState<'c, V> {
    open: Bound<'c, Vec<V>>,
    multiple: bool,
}

impl<V: Clone + PartialEq> AccordionState<'_, V> {
    fn is_open(&self, value: &V) -> bool {
        self.open.get().contains(value)
    }

    fn toggle(&self, value: &V) {
        let mut open = self.open.get_untracked();
        if open.contains(value) {
            open.retain(|other| other != value);
        } else {
            if !self.multiple {
                open.clear();
            }
            open.push(value.clone());
        }
        self.open.set(open);
    }
}

impl<'a, V: Clone + PartialEq + 'a> IntoView<'a> for Accordion<'a, V> {
    fn into_view(self) -> View<'a> {
        let Accordion { id, items, open, multiple, bordered, style } = self;
        scoped(move |cx| {
            let state = cx.alloc(AccordionState { open: open.mount(cx), multiple });
            let look = move |part| cx.look::<crate::looks::Accordion>(&crate::looks::AccordionOptions { bordered, part });
            let count = items.len();
            let sections = items.into_iter().enumerate().map(move |(index, item)| {
                let AccordionItem { value, title, icon, disabled, content } = item;
                let value: &V = cx.alloc(value);
                let content = cx.alloc(content);
                let header = look(AccordionPart::Header);
                column()
                    .when(index + 1 < count, |section| section.look(&look(AccordionPart::Divider)))
                    .child(
                        row().items_center()
                            .role(Role::Button)
                            .expanded(move || state.is_open(value))
                            .when(disabled, |header_el| header_el.aria_disabled(true).refine_style(&header.disabled))
                            .when(!disabled, |header| header.focusable().cursor_pointer().on_click(move |_| state.toggle(value)))
                            .look(&header)
                            .when_some(icon, |header, icon| header.child(Icon::new(icon)))
                            .when_some(title, |header, title| header.item(column().child(text(title)), |it| it.flex_1()))
                            .child(column().look(&look(AccordionPart::Chevron)).child(dynamic(move || Icon::new(if state.is_open(value) { IconName::ChevronUp } else { IconName::ChevronDown })))),
                    )
                    .child(show(move || state.is_open(value), move |inner| column().look(&look(AccordionPart::Body)).child(content.as_ref().map_or_else(View::empty, |content| content(inner.nest(cx)))).into_view()))
            });
            column()
                .id_spec(id)
                .look(&look(AccordionPart::Root))
                .children(sections)
                .refine_style(&style)
                .into_view()
        })
    }
}
