//! Elements and their builder traits, after GPUI: [`Styled`] for style
//! methods, [`ParentElement`] for children, [`InteractiveElement`] for
//! events and interaction states, [`FluentBuilder`] for `when`/`map`.
//!
//! Where GPUI re-renders a view to change its elements, a component here
//! runs once: `.reactive(|s| ..)` styles, closure children and `Prop`
//! values are bindings that update the element in place.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::refs::{ElementRef, NodeRef, ScrollHandle};
use super::{IntoProp, IntoView, Prop, Text, View, ViewInner, bind};
use crate::graph::{self, ACTIVE, AnchorSpec, Command, El, FOCUS, FOCUS_VISIBLE, HOVER, IconPaint, Placement, Scroll};
use crate::reactive::Scope;
use alloc::boxed::Box;

/// A callback receiving a mounted element.
pub(crate) type RefCallback<'a> = Box<dyn FnOnce(ElementRef) + 'a>;
use crate::events::{ClickEvent, Handlers, KeyEvent, MouseButton, PointerEvent, WheelEvent};
use crate::paint::{Bounds, Canvas};
use crate::style::{NodeKind, Style, StyleRefinement, Styled};
use crate::theme::{current_theme, theme};
type Refine<'a> = Box<dyn Fn(StyleRefinement) -> StyleRefinement + 'a>;
type Query<'a> = Box<dyn Fn(Bounds, StyleRefinement) -> StyleRefinement + 'a>;

/// An element's accessible name, description and link target, as the
/// builder holds them (borrowed text is kept until the element mounts).
#[derive(Default)]
struct AriaText<'a> {
    label: Option<Text<'a>>,
    description: Option<Text<'a>>,
    href: Option<Text<'a>>,
}

/// An element under construction: a box (`div`) or a text leaf (`text`).
/// It borrows for `'a`: its handlers, styles and text may use anything that
/// lives that long.
pub struct Div<'a> {
    kind: NodeKind,
    style: StyleRefinement,
    // Boxed: most elements have no state styles, and the builder moves the
    // element by value.
    hover: Option<Box<StyleRefinement>>,
    active: Option<Box<StyleRefinement>>,
    focus: Option<Box<StyleRefinement>>,
    group: Option<Text<'a>>,
    group_hover: Vec<(Text<'a>, StyleRefinement)>,
    group_active: Vec<(Text<'a>, StyleRefinement)>,
    reactive: Vec<Refine<'a>>,
    queries: Vec<Query<'a>>,
    children: Vec<View<'a>>,
    handlers: Handlers<'a>,
    id: Option<Text<'a>>,
    focusable: bool,
    refs: Vec<RefCallback<'a>>,
    text: Option<crate::view::TextSource<'a>>,
    icon: Option<(&'static str, f32, bool)>,
    canvas: Option<Box<dyn Fn(&mut Canvas, Bounds) + 'a>>,
    scroll: Option<(bool, bool, Option<&'a ScrollHandle>)>,
    anchor: Option<(Option<&'a NodeRef>, Placement, f32, Option<Prop<'a, (f32, f32)>>)>,
    dismiss: Option<Box<dyn Fn() + 'a>>,
    semantics: Option<Box<crate::a11y::Semantics>>,
    // The semantics' text, kept borrowed until the element mounts.
    aria_text: Option<Box<AriaText<'a>>>,
    states: Vec<(crate::a11y::State, Prop<'a, bool>)>,
    tab_stop: Option<Prop<'a, bool>>,
    value: Option<Prop<'a, Option<[f32; 3]>>>,
    focus_scope: Option<bool>,
    value_text: Option<crate::view::TextSource<'a>>,
    inert: Option<Prop<'a, bool>>,
}

impl<'a> Div<'a> {
    #[inline(always)]
    fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            style: StyleRefinement::default(),
            hover: None,
            active: None,
            focus: None,
            group: None,
            group_hover: Vec::new(),
            group_active: Vec::new(),
            reactive: Vec::new(),
            queries: Vec::new(),
            children: Vec::new(),
            handlers: Handlers::default(),
            id: None,
            focusable: false,
            refs: Vec::new(),
            text: None,
            icon: None,
            canvas: None,
            scroll: None,
            anchor: None,
            dismiss: None,
            semantics: None,
            aria_text: None,
            states: Vec::new(),
            tab_stop: None,
            value: None,
            focus_scope: None,
            value_text: None,
            inert: None,
        }
    }

    /// Mount this element and its subtree in `scope` (which its borrows
    /// outlive) under `parent` before `before`; `None` when `parent` is gone.
    pub(crate) fn mount<'c>(self, scope: Scope<'c, 'a>, parent: El, before: Option<El>) -> Option<El> {
        super::mount(View(super::ViewInner::Element(Box::new(self))), scope, parent, before).first().copied()
    }

    /// Create this element alone, in `scope` (`super::mount`'s worklist
    /// mounts its children, then runs the refs it returns).
    pub(crate) fn mount_own<'c>(self, scope: Scope<'c, 'a>, parent: El, before: Option<El>) -> Option<(El, Vec<View<'a>>, Vec<RefCallback<'a>>)> {
        let Div {
            kind,
            style,
            hover,
            active,
            focus,
            group,
            group_hover,
            group_active,
            reactive,
            queries,
            children,
            handlers,
            id,
            focusable,
            refs,
            text,
            icon,
            canvas,
            scroll,
            anchor,
            dismiss,
            mut semantics,
            aria_text,
            states,
            tab_stop,
            value,
            focus_scope,
            value_text,
            inert,
        } = self;
        // The element's handlers and dismiss callback live in `scope`, which
        // removes the element before freeing them. The graph keeps untyped
        // pointers; only the code that calls them reads through them.
        let handlers = (!handlers.is_empty()).then(|| scope.attach_handlers(handlers));
        let dismiss = dismiss.map(|dismiss| scope.attach_dismiss(dismiss));
        let id = id.map(|id| scope.text(id));
        let group_name = group.map(|group| scope.text(group));
        let el = graph::with(|graph| {
            let el = graph.create(kind, parent, before)?;
            let data = graph.data_mut(el)?;
            if id.is_some() || group_name.is_some() || handlers.is_some() {
                let extra = data.extra_mut();
                extra.id = id;
                extra.group = group_name;
                extra.handlers = handlers;
            }
            data.focusable = focusable;
            if let Some((data_path, stroke_width, fill)) = icon {
                graph.set_icon(el, Some(IconPaint { data: data_path, stroke_width, fill }));
            }
            graph.set_dismiss(el, dismiss);
            if let Some(aria_text) = aria_text {
                let AriaText { label, description, href } = *aria_text;
                let semantics = semantics.get_or_insert_with(Default::default);
                semantics.label = label.map(|text| scope.text(text)).or(semantics.label.take());
                semantics.description = description.map(|text| scope.text(text)).or(semantics.description.take());
                semantics.href = href.map(|text| scope.text(text)).or(semantics.href.take());
            }
            if let Some(semantics) = semantics {
                if let Some(data) = graph.data_mut(el) {
                    data.extra_mut().semantics = Some(semantics);
                }
            }
            if let Some((x, y, handle)) = &scroll {
                graph.set_scroll(el, Scroll { x: *x, y: *y, offset: (0.0, 0.0), max: (0.0, 0.0), setter: handle.map(|handle| handle.offset_signal()) });
            }
            Some(el)
        })
        .flatten()?;
        if let Some((_, _, Some(handle))) = &scroll {
            handle.attach(el);
        }
        bind_style(scope, el, style, hover, active, focus, group_hover, group_active, reactive, queries, focusable);
        match text {
            Some(crate::view::TextSource(crate::view::TextKind::Static(text))) => graph::send(Command::Text(el, scope.text(text))),
            Some(crate::view::TextSource(crate::view::TextKind::Dynamic(text))) => bind(scope, move || graph::send(Command::Text(el, text.get(scope)))),
            None => {}
        }
        if let Some(paint) = canvas
            && let Some(bounds) = graph::with(|graph| graph.bounds_signal(el)).flatten()
        {
            bind(scope, move || {
                let size = bounds.get().unwrap_or_default();
                let mut canvas = Canvas::default();
                paint(&mut canvas, Bounds::new(0.0, 0.0, size.width, size.height));
                graph::send(Command::Canvas(el, Some(alloc::rc::Rc::new(canvas.ops))));
            });
        }
        if let Some((to, placement, gap, point)) = anchor {
            bind(scope, move || {
                let target = to.and_then(|to| to.get()).map(|target| target.0);
                let point = point.as_ref().map(Prop::get);
                graph::send(Command::Anchor(el, Some(AnchorSpec { to: target, placement, gap, point })));
            });
        }
        for (state, on) in states {
            match on {
                Prop::Value(on) => graph::send(Command::State(el, state, on)),
                on => bind(scope, move || graph::send(Command::State(el, state, on.get()))),
            }
        }
        match value_text.map(|text| text.0) {
            Some(crate::view::TextKind::Static(text)) => graph::send(Command::ValueText(el, scope.text(text))),
            Some(crate::view::TextKind::Dynamic(read)) => bind(scope, move || graph::send(Command::ValueText(el, read.get(scope)))),
            None => {}
        }
        if let Some(trap) = focus_scope {
            graph::send(Command::FocusScope(el, trap));
        }
        match inert {
            Some(Prop::Value(inert)) => graph::send(Command::Inert(el, inert)),
            Some(inert) => bind(scope, move || graph::send(Command::Inert(el, inert.get()))),
            None => {}
        }
        match value {
            Some(Prop::Value(value)) => graph::send(Command::Value(el, value)),
            Some(value) => bind(scope, move || graph::send(Command::Value(el, value.get()))),
            None => {}
        }
        match tab_stop {
            Some(Prop::Value(stop)) => graph::send(Command::TabStop(el, stop)),
            Some(stop) => bind(scope, move || graph::send(Command::TabStop(el, stop.get()))),
            None => {}
        }
        Some((el, children, refs))
    }
}

#[allow(clippy::too_many_arguments)]
fn bind_style<'c, 'a: 'c>(
    scope: Scope<'c, 'a>,
    el: El,
    base: StyleRefinement,
    hover: Option<Box<StyleRefinement>>,
    active: Option<Box<StyleRefinement>>,
    focus: Option<Box<StyleRefinement>>,
    group_hover: Vec<(Text<'a>, StyleRefinement)>,
    group_active: Vec<(Text<'a>, StyleRefinement)>,
    reactive: Vec<Refine<'a>>,
    queries: Vec<Query<'a>>,
    focusable: bool,
) {
    // A focusable element shows a ring when the keyboard focuses it.
    let stateful = hover.is_some() || active.is_some() || focus.is_some() || focusable;
    let grouped = !group_hover.is_empty() || !group_active.is_empty();
    // A container query reads the element's own bounds.
    let own_bounds = if queries.is_empty() { None } else { graph::with(|graph| graph.bounds_signal(el)).flatten() };
    let themed = !reactive.is_empty()
        || !queries.is_empty()
        || base.uses_theme()
        || [&hover, &active, &focus].into_iter().flatten().any(|refinement| refinement.uses_theme())
        || group_hover.iter().chain(&group_active).any(|(_, refinement)| refinement.uses_theme());
    if !stateful && !grouped && !themed {
        let mut style = Style::default();
        base.apply(&mut style, &current_theme());
        graph::send(Command::Style(el, Box::new(style)));
        return;
    }
    let state = if stateful { graph::with(|graph| graph.state_signal(el)).flatten() } else { None };
    bind(scope, move || {
        let theme = if themed { theme() } else { current_theme() };
        let mut style = Style::default();
        base.apply(&mut style, &theme);
        for refine in &reactive {
            refine(StyleRefinement::default()).apply(&mut style, &theme);
        }
        if let Some(bounds) = own_bounds {
            let bounds = bounds.get().unwrap_or_default();
            for query in &queries {
                query(bounds, StyleRefinement::default()).apply(&mut style, &theme);
            }
        }
        let own = state.and_then(|state| state.get()).unwrap_or(0);
        if own & FOCUS_VISIBLE != 0 && focusable && style.ring == 0.0 {
            style.ring = 2.0;
            style.ring_color = crate::theme::token_id("ring").map(|id| theme.token(id));
        }
        if own & FOCUS != 0
            && let Some(focus) = &focus
        {
            focus.apply(&mut style, &theme);
        }
        let group_state = |name: &str| {
            let group = graph::with(|graph| graph.group_of(el, name)).flatten();
            group.and_then(|group| graph::with(|graph| graph.state_signal(group)).flatten()).and_then(|signal| signal.get()).unwrap_or(0)
        };
        for (name, refinement) in &group_hover {
            if group_state(name) & HOVER != 0 {
                refinement.apply(&mut style, &theme);
            }
        }
        if own & HOVER != 0
            && let Some(hover) = &hover
        {
            hover.apply(&mut style, &theme);
        }
        for (name, refinement) in &group_active {
            if group_state(name) & ACTIVE != 0 {
                refinement.apply(&mut style, &theme);
            }
        }
        if own & ACTIVE != 0
            && let Some(active) = &active
        {
            active.apply(&mut style, &theme);
        }
        graph::send(Command::Style(el, Box::new(style)));
    });
}

impl Styled for Div<'_> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a> IntoView<'a> for Div<'a> {
    fn into_view(self) -> View<'a> {
        View(ViewInner::Element(Box::new(self)))
    }
}

/// A box, as GPUI's `div()`.
#[inline(always)]
pub fn div<'a>() -> Div<'a> {
    Div::new(NodeKind::Box)
}

/// A horizontal flex row with centered items, as GPUI-Kit's `h_flex()`.
#[inline(always)]
pub fn h_flex<'a>() -> Div<'a> {
    div().flex().flex_row().items_center()
}

/// A vertical flex column, as GPUI-Kit's `v_flex()`.
#[inline(always)]
pub fn v_flex<'a>() -> Div<'a> {
    div().flex().flex_col()
}

/// A text leaf. `content` is a string (borrowed or owned) or a closure
/// that returns one.
#[inline(always)]
pub fn text<'a>(content: impl super::IntoText<'a>) -> Div<'a> {
    let mut div = Div::new(NodeKind::Text);
    div.text = Some(content.into_text());
    div
}

/// A focusable box that reacts to Enter and Space like a click.
#[inline(always)]
pub fn button<'a>() -> Div<'a> {
    let mut div = div().cursor_pointer().role(crate::a11y::Role::Button);
    div.focusable = true;
    div
}

/// A box painted by `paint`, which receives the box's local bounds and runs
/// again when they or what it reads change.
pub fn canvas<'a>(paint: impl Fn(&mut Canvas, Bounds) + 'a) -> Div<'a> {
    let mut div = div();
    div.canvas = Some(Box::new(paint));
    div
}

/// An icon box: path data in a 24 × 24 box.
pub(crate) fn icon_element<'a>(data: &'static str, stroke_width: f32, fill: bool) -> Div<'a> {
    let mut div = div();
    div.icon = Some((data, stroke_width, fill));
    div
}

/// Children, as GPUI's `ParentElement`.
pub trait ParentElement<'a>: Sized {
    fn children_mut(&mut self) -> &mut Vec<View<'a>>;

    #[inline(always)]
    fn child(mut self, child: impl IntoView<'a>) -> Self {
        self.children_mut().push(child.into_view());
        self
    }

    #[inline(always)]
    fn children<V: IntoView<'a>>(mut self, children: impl IntoIterator<Item = V>) -> Self {
        self.children_mut().extend(children.into_iter().map(IntoView::into_view));
        self
    }
}

impl<'a> ParentElement<'a> for Div<'a> {
    fn children_mut(&mut self) -> &mut Vec<View<'a>> {
        &mut self.children
    }
}

/// `when`, `when_some` and `map`, as GPUI's `FluentBuilder`. These run once,
/// when the builder runs; use `.reactive` for styles that follow signals.
pub trait FluentBuilder: Sized {
    #[inline(always)]
    fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if condition { then(self) } else { self }
    }

    #[inline(always)]
    fn when_some<T>(self, option: Option<T>, then: impl FnOnce(Self, T) -> Self) -> Self {
        match option {
            Some(value) => then(self, value),
            None => self,
        }
    }

    #[inline(always)]
    fn when_none<T>(self, option: &Option<T>, then: impl FnOnce(Self) -> Self) -> Self {
        if option.is_none() { then(self) } else { self }
    }

    #[inline(always)]
    fn map(self, f: impl FnOnce(Self) -> Self) -> Self {
        f(self)
    }
}

impl<T: Styled> FluentBuilder for T {}

/// Events and interaction states, as GPUI's `InteractiveElement` and
/// `StatefulInteractiveElement`. Handlers take only the event: there is no
/// window or context, since the reactive runtime is ambient.
pub trait InteractiveElement<'a>: Sized {
    fn div_mut(&mut self) -> &mut Div<'a>;

    /// An id, for tests (`"#id"` targets) and debugging. Borrowed text is
    /// kept as it is.
    #[inline(always)]
    fn id(mut self, id: impl Into<Text<'a>>) -> Self {
        self.div_mut().id = Some(id.into());
        self
    }

    #[inline(always)]
    fn on_click(mut self, handler: impl Fn(&ClickEvent) + 'a) -> Self {
        self.div_mut().handlers.click.push(Box::new(handler));
        self
    }

    #[inline(always)]
    fn on_mouse_down(mut self, button: MouseButton, handler: impl Fn(&PointerEvent) + 'a) -> Self {
        self.div_mut().handlers.mouse_down.push((button, Box::new(handler)));
        self
    }

    #[inline(always)]
    fn on_mouse_up(mut self, button: MouseButton, handler: impl Fn(&PointerEvent) + 'a) -> Self {
        self.div_mut().handlers.mouse_up.push((button, Box::new(handler)));
        self
    }

    /// Pointer moves over the element, and every move while a press that
    /// started on it is held (`event.pressed`), for dragging.
    #[inline(always)]
    fn on_mouse_move(mut self, handler: impl Fn(&PointerEvent) + 'a) -> Self {
        self.div_mut().handlers.mouse_move.push(Box::new(handler));
        self
    }

    #[inline(always)]
    fn on_hover(mut self, handler: impl Fn(bool) + 'a) -> Self {
        self.div_mut().handlers.hover.push(Box::new(handler));
        self
    }

    #[inline(always)]
    fn on_scroll_wheel(mut self, handler: impl Fn(&WheelEvent) + 'a) -> Self {
        self.div_mut().handlers.wheel.push(Box::new(handler));
        self
    }

    /// Keys pressed while the element or a descendant has focus.
    #[inline(always)]
    fn on_key_down(mut self, handler: impl Fn(&KeyEvent) + 'a) -> Self {
        self.div_mut().handlers.key_down.push(Box::new(handler));
        self
    }

    /// Text typed while the element or a descendant has focus.
    #[inline(always)]
    fn on_text_input(mut self, handler: impl Fn(&str) + 'a) -> Self {
        self.div_mut().handlers.text.push(Box::new(handler));
        self
    }

    #[inline(always)]
    fn on_focus_change(mut self, handler: impl Fn(bool) + 'a) -> Self {
        self.div_mut().handlers.focus.push(Box::new(handler));
        self
    }

    /// What the element is, for assistive technology (`crate::a11y`).
    #[inline(always)]
    fn role(mut self, role: crate::a11y::Role) -> Self {
        self.div_mut().semantics.get_or_insert_with(Default::default).role = Some(role);
        self
    }

    /// The element's accessible name, when its text does not say it.
    #[inline(always)]
    fn aria_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.div_mut().aria_text.get_or_insert_with(Default::default).label = Some(label.into());
        self
    }

    /// A longer description for assistive technology.
    #[inline(always)]
    fn aria_description(mut self, description: impl Into<Text<'a>>) -> Self {
        self.div_mut().aria_text.get_or_insert_with(Default::default).description = Some(description.into());
        self
    }

    /// Whether a checkbox, switch, radio or tab is on: a value or a signal,
    /// followed as it changes.
    #[inline(always)]
    fn checked(self, checked: impl IntoProp<'a, bool>) -> Self {
        self.a11y_state(crate::a11y::State::Checked, checked)
    }

    /// Whether a tab, option or row is the chosen one.
    #[inline(always)]
    fn selected_state(self, selected: impl IntoProp<'a, bool>) -> Self {
        self.a11y_state(crate::a11y::State::Selected, selected)
    }

    /// Whether what it controls (a panel, a menu) is shown.
    #[inline(always)]
    fn expanded(self, expanded: impl IntoProp<'a, bool>) -> Self {
        self.a11y_state(crate::a11y::State::Expanded, expanded)
    }

    /// Shown but not usable, for assistive technology.
    #[inline(always)]
    fn aria_disabled(self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.a11y_state(crate::a11y::State::Disabled, disabled)
    }

    /// A modal overlay (put it in a `portal`): while it is mounted, focus
    /// is inside it and Tab cycles through it; when it goes, focus returns
    /// to what had it before.
    #[inline(always)]
    fn modal(mut self) -> Self {
        self.div_mut().focus_scope = Some(true);
        self
    }

    /// Whether the element is inert, as content leaving with an exit
    /// transition: still drawn, but its subtree takes no pointer events,
    /// no focus (focus inside goes back as if it were removed) and is not
    /// read by assistive technology.
    #[inline(always)]
    fn inert(mut self, inert: impl IntoProp<'a, bool>) -> Self {
        self.div_mut().inert = Some(inert.into_prop());
        self
    }

    /// An overlay that takes focus when it opens (its first focusable
    /// element) and gives it back when it closes, as a menu. Tab is not
    /// held inside: see [`modal`](Self::modal).
    #[inline(always)]
    fn focus_scope(mut self) -> Self {
        self.div_mut().focus_scope = Some(false);
        self
    }

    /// The value as text for assistive technology, as a select's chosen
    /// option: fixed or from a closure.
    #[inline(always)]
    fn aria_value_text(mut self, text: impl crate::view::IntoText<'a>) -> Self {
        self.div_mut().value_text = Some(text.into_text());
        self
    }

    /// A range's `[value, minimum, maximum]` (`None`: indeterminate), for
    /// assistive technology: a value or a signal.
    #[inline(always)]
    fn aria_value(mut self, value: impl IntoProp<'a, Option<[f32; 3]>>) -> Self {
        self.div_mut().value = Some(value.into_prop());
        self
    }

    /// A state assistive technology reads: a value or a signal.
    #[inline(always)]
    fn a11y_state(mut self, state: crate::a11y::State, on: impl IntoProp<'a, bool>) -> Self {
        self.div_mut().states.push((state, on.into_prop()));
        self
    }

    /// The URL a link opens.
    #[inline(always)]
    fn href(mut self, href: impl Into<Text<'a>>) -> Self {
        self.div_mut().aria_text.get_or_insert_with(Default::default).href = Some(href.into());
        self
    }

    /// Make the element take focus on click and with Tab, as GPUI's
    /// `track_focus`.
    #[inline(always)]
    fn focusable(mut self) -> Self {
        self.div_mut().focusable = true;
        self
    }

    /// Whether Tab stops here (a focusable element's default). A group with
    /// a roving stop, as tabs or a radio group, gives it to one member and
    /// moves focus within with the arrows.
    #[inline(always)]
    fn tab_stop(mut self, stop: impl IntoProp<'a, bool>) -> Self {
        self.div_mut().tab_stop = Some(stop.into_prop());
        self
    }

    /// The style while the pointer is over the element.
    #[inline(always)]
    fn hover(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let div = self.div_mut();
        let slot = div.hover.get_or_insert_with(Default::default);
        **slot = f(core::mem::take(&mut **slot));
        self
    }

    /// The style while the element is pressed.
    #[inline(always)]
    fn active(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let div = self.div_mut();
        let slot = div.active.get_or_insert_with(Default::default);
        **slot = f(core::mem::take(&mut **slot));
        self
    }

    /// The style while the element has focus.
    #[inline(always)]
    fn focus(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let div = self.div_mut();
        let slot = div.focus.get_or_insert_with(Default::default);
        **slot = f(core::mem::take(&mut **slot));
        self
    }

    /// Name a group, whose hover and press its descendants can style with
    /// `group_hover` and `group_active`.
    #[inline(always)]
    fn group(mut self, name: impl Into<Text<'a>>) -> Self {
        self.div_mut().group = Some(name.into());
        self
    }

    #[inline(always)]
    fn group_hover(mut self, name: impl Into<Text<'a>>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.div_mut().group_hover.push((name.into(), f(StyleRefinement::default())));
        self
    }

    #[inline(always)]
    fn group_active(mut self, name: impl Into<Text<'a>>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.div_mut().group_active.push((name.into(), f(StyleRefinement::default())));
        self
    }

    /// A style that follows signals: `f` runs tracked and again when what it
    /// read changes. `.reactive(move |s| s.when(selected(), |s| s.bg(..)))`.
    #[inline(always)]
    fn reactive(mut self, f: impl Fn(StyleRefinement) -> StyleRefinement + 'a) -> Self {
        self.div_mut().reactive.push(Box::new(f));
        self
    }

    /// A container query: style the element from its own laid-out size, as
    /// CSS `@container` does (`f` gets the bounds of the last layout).
    /// A style that changes the size feeds back a frame at a time, within
    /// the depth rule of `notify_rounds` (verified), so it cannot loop.
    #[inline(always)]
    fn container_query(mut self, f: impl Fn(Bounds, StyleRefinement) -> StyleRefinement + 'a) -> Self {
        self.div_mut().queries.push(Box::new(f));
        self
    }

    /// Call `f` with the mounted element, untracked, as Solid's `ref`.
    #[inline(always)]
    fn with_ref(mut self, f: impl FnOnce(ElementRef) + 'a) -> Self {
        self.div_mut().refs.push(Box::new(f));
        self
    }

    /// Store the mounted element in `node_ref` (made with `cx.node_ref()`).
    #[inline(always)]
    fn node_ref(self, node_ref: &'a NodeRef) -> Self {
        self.with_ref(move |el| node_ref.set(Some(el)))
    }

    /// Scroll vertically under the wheel, as GPUI's `overflow_y_scroll`.
    #[inline(always)]
    fn overflow_y_scroll(mut self) -> Self {
        let div = self.div_mut();
        let handle = div.scroll.take().and_then(|(_, _, handle)| handle);
        div.scroll = Some((false, true, handle));
        self
    }

    #[inline(always)]
    fn overflow_x_scroll(mut self) -> Self {
        let div = self.div_mut();
        let handle = div.scroll.take().and_then(|(_, _, handle)| handle);
        div.scroll = Some((true, false, handle));
        self
    }

    #[inline(always)]
    fn overflow_scroll(mut self) -> Self {
        let div = self.div_mut();
        let handle = div.scroll.take().and_then(|(_, _, handle)| handle);
        div.scroll = Some((true, true, handle));
        self
    }

    /// Connect a scroll container to `handle`, to read or set its offset.
    #[inline(always)]
    fn track_scroll(mut self, handle: &'a ScrollHandle) -> Self {
        let div = self.div_mut();
        let (x, y) = div.scroll.take().map_or((false, true), |(x, y, _)| (x, y));
        div.scroll = Some((x, y, Some(handle)));
        self
    }

    /// Place this element in the overlay layer next to `to`, flipping and
    /// clamping to stay in the window. Use it on content mounted with
    /// [`super::portal`].
    #[inline(always)]
    fn anchored(mut self, to: &'a NodeRef, placement: Placement, gap: f32) -> Self {
        self.div_mut().anchor = Some((Some(to), placement, gap, None));
        self
    }

    /// Place this overlay element at a window point, as a context menu.
    #[inline(always)]
    fn anchored_at(mut self, point: impl IntoProp<'a, (f32, f32)>, placement: Placement) -> Self {
        self.div_mut().anchor = Some((None, placement, 0.0, Some(point.into_prop())));
        self
    }

    /// Center this overlay element in the window, as a dialog.
    #[inline(always)]
    fn centered(mut self) -> Self {
        self.div_mut().anchor = Some((None, Placement::Center, 0.0, None));
        self
    }

    /// Call `f` on Escape, or when a press lands outside this element, while
    /// it is the topmost such element.
    #[inline(always)]
    fn on_dismiss(mut self, f: impl Fn() + 'a) -> Self {
        self.div_mut().dismiss = Some(Box::new(f));
        self
    }
}

impl<'a> InteractiveElement<'a> for Div<'a> {
    #[inline(always)]
    fn div_mut(&mut self) -> &mut Div<'a> {
        self
    }
}

