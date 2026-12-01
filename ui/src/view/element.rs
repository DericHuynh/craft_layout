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
use crate::graph::{self, AnchorSpec, Command, El, FOCUS_VISIBLE, IconPaint, Placement, Scroll};
use crate::reactive::Scope;
use crate::name::{Id, IdKey, IdSpec};
use alloc::boxed::Box;

/// A callback receiving a mounted element.
pub(crate) type RefCallback<'a> = Box<dyn FnOnce(ElementRef) + 'a>;
use crate::events::{ClickEvent, Handlers, KeyEvent, MouseButton, PointerEvent, WheelEvent};
use crate::paint::{Bounds, Canvas};
use crate::style::{ContainerStyle, Direction, GridStyle, NodeKind, Op, SequenceStyle, Style, StyleRefinement, Styled};
use super::arrange::{Arrangement, Child, Grid, ItemBuilder, ItemSpec, Overlay, OverlayItem, Sequence};
use core::marker::PhantomData;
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

/// An element under construction, untyped: what every element has (style,
/// handlers, text, children with their items). Builders hold it inside a
/// [`Div`], typed by its arrangement; components reach it through
/// [`InteractiveElement::div_mut`]. It borrows for `'a`: its handlers, styles
/// and text may use anything that lives that long.
pub struct Element<'a> {
    kind: NodeKind,
    pub(crate) style: StyleRefinement,
    /// Styles under conditions (`crate::condition`), in declaration order.
    conditions: Vec<(crate::condition::Condition, StyleRefinement)>,
    group: Option<crate::name::NameId>,
    /// Its peer and container names (`.peer`, `.container`).
    names: Option<Box<(Option<crate::name::NameId>, Option<crate::name::NameId>)>>,
    pub(crate) reactive: Vec<Refine<'a>>,
    queries: Vec<Query<'a>>,
    pub(crate) children: Vec<Child<'a>>,
    handlers: Handlers<'a>,
    id: Option<IdSpec>,
    focusable: bool,
    refs: Vec<RefCallback<'a>>,
    text: Option<crate::view::TextSource<'a>>,
    /// An icon: its path, its path right to left (`IconKey::mirrored`), its
    /// stroke width and whether it is filled. Boxed: few elements are icons.
    icon: Option<Box<(&'static str, Option<&'static str>, f32, bool)>>,
    canvas: Option<Box<dyn Fn(&mut Canvas, Bounds) + 'a>>,
    scroll: Option<(bool, bool, Option<&'a ScrollHandle>)>,
    anchor: Option<(Option<&'a NodeRef>, Placement, f32, Option<Prop<'a, (f32, f32)>>)>,
    dismiss: Option<Box<dyn Fn() + 'a>>,
    semantics: Option<Box<crate::a11y::Semantics>>,
    // The semantics' text, kept borrowed until the element mounts.
    aria_text: Option<Box<AriaText<'a>>>,
    states: Vec<(crate::a11y::State, Prop<'a, bool>)>,
    /// Apps' states (`StateKey`), as their bits.
    app_states: Vec<(u32, Prop<'a, bool>)>,
    /// Properties that ease when they change, and how.
    transition: Option<(crate::motion::Props, crate::motion::Motion)>,
    tab_stop: Option<Prop<'a, bool>>,
    value: Option<Prop<'a, Option<[f32; 3]>>>,
    focus_scope: Option<bool>,
    value_text: Option<crate::view::TextSource<'a>>,
    inert: Option<Prop<'a, bool>>,
}

impl<'a> Element<'a> {
    #[inline(always)]
    pub(crate) fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            style: StyleRefinement::default(),
            conditions: Vec::new(),
            group: None,
            names: None,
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
            app_states: Vec::new(),
            transition: None,
            tab_stop: None,
            value: None,
            focus_scope: None,
            value_text: None,
            inert: None,
        }
    }

    /// Apply a recipe's look (`crate::recipe`): its base style now, and its
    /// hover, press and focus styles as those states. Its selected and
    /// disabled styles are the component's to apply when they hold.
    pub fn look(mut self, look: &crate::recipe::Look) -> Self {
        self.style().refine(&look.base);
        use crate::a11y::State;
        // Focus first: hover and press win over it.
        for (state, layer) in [(State::Focus, &look.focus), (State::Hover, &look.hover), (State::Pressed, &look.active)] {
            if !layer.is_empty() {
                self.add_condition(state.into(), |s| {
                    let mut s = s;
                    s.refine(layer);
                    s
                });
            }
        }
        self
    }

    /// Add `f`'s style under `condition`: to the earlier entry with the same
    /// condition when there is one, so it keeps its place in the order.
    fn add_condition(&mut self, condition: crate::condition::Condition, f: impl FnOnce(StyleRefinement) -> StyleRefinement) {
        match self.conditions.iter_mut().find(|(known, _)| *known == condition) {
            Some((_, style)) => *style = f(core::mem::take(style)),
            None => self.conditions.push((condition, f(StyleRefinement::default()))),
        }
    }

    /// The id a component was given (see `identified_component!`).
    pub(crate) fn id_spec(mut self, spec: Option<IdSpec>) -> Self {
        if spec.is_some() {
            self.id = spec;
        }
        self
    }

    /// Mount this element and its subtree in `scope` (which its borrows
    /// outlive) under `parent` before `before`, as a child its parent gave
    /// `item`; `None` when `parent` is gone.
    pub(crate) fn mount_item<'c>(self, scope: Scope<'c, 'a>, parent: El, before: Option<El>, item: Option<&'c ItemSpec<'a>>) -> Option<El> {
        super::mount_item(View(super::ViewInner::Element(Box::new(self))), scope, parent, before, item).first().copied()
    }

    /// Create this element alone, in `scope` (`super::mount`'s worklist
    /// mounts its children, then runs the refs it returns).
    pub(crate) fn mount_own<'c>(self, scope: Scope<'c, 'a>, parent: El, before: Option<El>, item: Option<&'c ItemSpec<'a>>) -> Option<(El, Vec<Child<'a>>, Vec<RefCallback<'a>>)> {
        let Element {
            kind,
            style,
            conditions,
            group,
            names,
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
            app_states,
            transition,
            tab_stop,
            value,
            focus_scope,
            value_text,
            inert,
        } = self;
        // The element's handlers and dismiss callback live in `scope`, which
        // removes the element before freeing them. The graph keeps untyped
        // pointers; only the code that calls them reads through them.
        // Text made from a message records the message, for the semantic tree.
        if let Some(crate::view::TextSource(crate::view::TextKind::Message(name, _))) = &text {
            semantics.get_or_insert_with(Default::default).label_message = Some(*name);
        }
        let handlers = (!handlers.is_empty()).then(|| scope.attach_handlers(handlers));
        let dismiss = dismiss.map(|dismiss| scope.attach_dismiss(dismiss));
        let id = id.map(|spec| spec.resolve(scope.reparent(), parent));
        let group_name = group;
        let el = graph::with(|graph| {
            let el = graph.create(kind, parent, before)?;
            let data = graph.data_mut(el)?;
            if group_name.is_some() || handlers.is_some() || names.is_some() {
                let extra = data.extra_mut();
                extra.group = group_name;
                extra.handlers = handlers;
                if let Some(names) = &names {
                    (extra.peer, extra.container) = **names;
                }
            }
            data.focusable = focusable;
            if let Some(id) = id {
                graph.set_id(el, id);
            }
            if let Some(icon) = icon {
                let (data_path, mirrored, stroke_width, fill) = *icon;
                graph.set_icon(el, Some(IconPaint { data: data_path, mirrored, stroke_width, fill }));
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
        bind_style(scope, el, style, item, conditions, reactive, queries, focusable, transition);
        match text {
            Some(crate::view::TextSource(crate::view::TextKind::Static(text) | crate::view::TextKind::Message(_, text))) => graph::send(Command::Text(el, scope.text(text))),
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
        for (bit, on) in app_states {
            match on {
                Prop::Value(on) => graph::send(Command::StateBit(el, bit, on)),
                on => bind(scope, move || graph::send(Command::StateBit(el, bit, on.get()))),
            }
        }
        match value_text.map(|text| text.0) {
            Some(crate::view::TextKind::Static(text) | crate::view::TextKind::Message(_, text)) => graph::send(Command::ValueText(el, scope.text(text))),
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

/// Bind the style of `el`, which has none of its own (a text view), to the
/// item its parent gave it.
pub(crate) fn bind_item_style<'c, 'a: 'c>(scope: Scope<'c, 'a>, el: El, item: &'c ItemSpec<'a>) {
    bind_style(scope, el, StyleRefinement::default(), Some(item), Vec::new(), Vec::new(), Vec::new(), false, None);
}

/// Bind `el`'s style: resolved in the documented order (`crate::condition`)
/// and again when what it read changes.
#[allow(clippy::too_many_arguments)]
fn bind_style<'c, 'a: 'c>(
    scope: Scope<'c, 'a>,
    el: El,
    base: StyleRefinement,
    item: Option<&'c ItemSpec<'a>>,
    conditions: Vec<(crate::condition::Condition, StyleRefinement)>,
    reactive: Vec<Refine<'a>>,
    queries: Vec<Query<'a>>,
    focusable: bool,
    transition: Option<(crate::motion::Props, crate::motion::Motion)>,
) {
    // A focusable element shows a ring when the keyboard focuses it.
    let stateful = focusable || conditions.iter().any(|(condition, _)| condition.reads_own_state());
    // A container query reads the element's own bounds.
    let own_bounds = if queries.is_empty() { None } else { graph::with(|graph| graph.bounds_signal(el)).flatten() };
    let themed = !reactive.is_empty() || !queries.is_empty() || base.uses_theme() || conditions.iter().any(|(_, refinement)| refinement.uses_theme());
    // The layout rules of the scope it is built in (`with_layout`).
    let layout = crate::style::scoped_layout();
    let themed = themed || item.is_some_and(|item| item.is_reactive() || item.base.uses_theme());
    if !stateful && conditions.is_empty() && !themed && transition.is_none() {
        let mut style = Style::default();
        style.layout = layout;
        let theme = current_theme();
        base.apply(&mut style, &theme);
        if let Some(item) = item {
            item.apply(&mut style, &theme);
        }
        graph::send(Command::Style(el, Box::new(style)));
        return;
    }
    if conditions.iter().any(|(condition, _)| matches!(condition.0, crate::condition::Kind::Has(_))) {
        graph::with(|graph| graph.watch_has(el));
    }
    if crate::condition::recording_layers() && (!conditions.is_empty() || !reactive.is_empty()) {
        let layers = core::iter::once((String::from("base"), base.set_fields()))
            .chain((0..reactive.len()).map(|n| (alloc::format!("reactive {}", n + 1), Vec::new())))
            .chain(conditions.iter().map(|(condition, refinement)| (alloc::format!("when {}", condition.describe()), refinement.set_fields())))
            .collect();
        graph::send(Command::Layers(el, layers));
    }
    let state = if stateful { graph::with(|graph| graph.state_signal(el)).flatten() } else { None };
    let moving: &core::cell::RefCell<Option<crate::motion::Transition>> = scope.alloc(core::cell::RefCell::new(None));
    bind(scope, move || {
        let theme = if themed { theme() } else { current_theme() };
        let mut style = Style::default();
        style.layout = layout;
        base.apply(&mut style, &theme);
        // What its parent says of it, over its own base.
        if let Some(item) = item {
            item.apply(&mut style, &theme);
        }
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
        if own & u64::from(FOCUS_VISIBLE) != 0 && focusable && style.outline == [0.0; 4] {
            // The focus ring's look comes from its recipe.
            crate::recipe::ambient_look::<crate::looks::FocusIndicator>(&()).base.apply(&mut style, &theme);
        }
        for (condition, refinement) in &conditions {
            if condition.holds(el, own) {
                refinement.apply(&mut style, &theme);
            }
        }
        // Last: transitions ease towards the resolved style.
        if let Some((props, motion)) = transition {
            style = crate::motion::transitioned(moving, style, props, motion);
        }
        graph::send(Command::Style(el, Box::new(style)));
    });
}

impl Styled for Element<'_> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a> IntoView<'a> for Element<'a> {
    fn into_view(self) -> View<'a> {
        View(ViewInner::Element(Box::new(self)))
    }
}

/// An element under construction, typed by how it arranges its children:
/// a [`Sequence`] (`row`, `column`, `sequence`), a [`Grid`] (`grid`) or an
/// [`Overlay`] (`overlay`). Its own parameters are its arrangement's
/// (`SequenceStyle`, `GridStyle`), and the children it adds take its
/// arrangement's item (`.item(child, |it| ..)`, `crate::view::arrange`).
/// It borrows for `'a`.
pub struct Div<'a, L: Arrangement = Sequence> {
    pub(crate) el: Element<'a>,
    layout: PhantomData<L>,
}

impl<'a, L: Arrangement> Div<'a, L> {
    #[inline(always)]
    pub(crate) fn wrap(el: Element<'a>) -> Self {
        Div { el, layout: PhantomData }
    }

    /// Apply a recipe's look (`crate::recipe`): its base style now, and its
    /// hover, press and focus styles as those states.
    #[inline(always)]
    pub fn look(mut self, look: &crate::recipe::Look) -> Self {
        self.el = self.el.look(look);
        self
    }

    /// The id a component was given (see `identified_component!`).
    #[inline(always)]
    pub(crate) fn id_spec(mut self, spec: Option<IdSpec>) -> Self {
        self.el = self.el.id_spec(spec);
        self
    }

    /// Mount this element and its subtree (see `Element::mount_item`).
    pub(crate) fn mount_item<'c>(self, scope: Scope<'c, 'a>, parent: El, before: Option<El>, item: Option<&'c ItemSpec<'a>>) -> Option<El> {
        self.el.mount_item(scope, parent, before, item)
    }
}

impl<L: Arrangement> Styled for Div<'_, L> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.el.style
    }
}

impl SequenceStyle for Div<'_, Sequence> {}
impl ContainerStyle for Div<'_, Sequence> {}
impl GridStyle for Div<'_, Grid> {}
impl ContainerStyle for Div<'_, Grid> {}

impl<'a, L: Arrangement> IntoView<'a> for Div<'a, L> {
    #[inline(always)]
    fn into_view(self) -> View<'a> {
        self.el.into_view()
    }
}

/// A row: children left to right (right to left under `Dir::Rtl`),
/// stretched across it unless `items_*` says otherwise.
#[inline(always)]
pub fn row<'a>() -> Div<'a, Sequence> {
    column().op(Op::Direction(Direction::Row, false))
}

/// A column: children top to bottom, stretched across it unless `items_*`
/// says otherwise.
#[inline(always)]
pub fn column<'a>() -> Div<'a, Sequence> {
    Div::wrap(Element::new(NodeKind::Box))
}

/// A sequence along `axis`: a row or a column, which can follow a signal
/// (`sequence(move || if wide.get() { Axis::X } else { Axis::Y })`); its
/// items keep their type either way.
#[inline(always)]
pub fn sequence<'a>(axis: impl IntoProp<'a, craft_layout::Axis>) -> Div<'a, Sequence> {
    match axis.into_prop() {
        Prop::Value(axis) => column().axis(axis),
        axis => column().reactive(move |s| s.axis(axis.get())),
    }
}

/// A grid: children in the cells of its columns (`grid_cols`), row after row.
#[inline(always)]
pub fn grid<'a>() -> Div<'a, Grid> {
    Div::wrap(Element::new(NodeKind::Box)).op(Op::Display(crate::style::Display::Grid))
}

/// An overlay: each child alone in its content box, placed by its insets
/// (its items are `OverlayItem`s), as a stack of layers.
#[inline(always)]
pub fn overlay<'a>() -> Div<'a, Overlay> {
    Div::wrap(Element::new(NodeKind::Box)).op(Op::Display(crate::style::Display::Overlay))
}

/// GPUI's `div()`: a column (`column()`), for code ported from GPUI.
#[inline(always)]
pub fn div<'a>() -> Div<'a> {
    column()
}

/// GPUI-Kit's `h_flex()`: a row with its items centered (`row().items_center()`).
#[inline(always)]
pub fn h_flex<'a>() -> Div<'a> {
    row().items_center()
}

/// GPUI-Kit's `v_flex()`: a column (`column()`).
#[inline(always)]
pub fn v_flex<'a>() -> Div<'a> {
    column()
}

/// A text leaf. `content` is a string (borrowed or owned) or a closure
/// that returns one.
#[inline(always)]
pub fn text<'a>(content: impl super::IntoText<'a>) -> Div<'a> {
    let mut el = Element::new(NodeKind::Text);
    el.text = Some(content.into_text());
    Div::wrap(el)
}

/// A focusable box that reacts to Enter and Space like a click: a column.
#[inline(always)]
pub fn button<'a>() -> Div<'a> {
    let mut div = column().cursor_pointer().role(crate::a11y::Role::Button);
    div.el.focusable = true;
    div
}

/// A box painted by `paint`, which receives the box's local bounds and runs
/// again when they or what it reads change.
pub fn canvas<'a>(paint: impl Fn(&mut Canvas, Bounds) + 'a) -> Div<'a> {
    let mut div = column();
    div.el.canvas = Some(Box::new(paint));
    div
}

/// An icon box: path data in a 24 × 24 box.
pub(crate) fn icon_element<'a>(data: &'static str, stroke_width: f32, fill: bool) -> Div<'a> {
    let mut div = column();
    div.el.icon = Some(Box::new((data, None, stroke_width, fill)));
    div
}

impl Div<'_> {
    /// The icon's path right to left (`IconKey::mirrored`).
    #[inline(always)]
    pub(crate) fn mirrored_icon(mut self, path: Option<&'static str>) -> Self {
        if let Some(icon) = &mut self.el.icon {
            icon.1 = path;
        }
        self
    }
}

/// Children, as GPUI's `ParentElement`, with the item the parent gives
/// each (`LAYOUT.md` §2.3): `child` takes the default, `item` sets one of
/// the parent's arrangement, `overlay` takes the child out of the flow.
pub trait ParentElement<'a>: Sized {
    /// How this element arranges its children: their items' type.
    type Layout: Arrangement;

    fn children_mut(&mut self) -> &mut Vec<Child<'a>>;

    #[inline(always)]
    fn child(mut self, child: impl IntoView<'a>) -> Self {
        self.children_mut().push(Child::plain(child.into_view()));
        self
    }

    #[inline(always)]
    fn children<V: IntoView<'a>>(mut self, children: impl IntoIterator<Item = V>) -> Self {
        self.children_mut().extend(children.into_iter().map(|child| Child::plain(child.into_view())));
        self
    }

    /// Children with their items as another builder took them (a component
    /// passing on the children it was given).
    #[inline(always)]
    fn child_items(mut self, children: Vec<Child<'a>>) -> Self {
        self.children_mut().extend(children);
        self
    }

    /// Add `child` with the item `item` makes, of this element's
    /// arrangement: `row().item(search, |it| it.grow(1.0))`,
    /// `grid().item(chart, |it| it.span(2, 1))`.
    #[inline(always)]
    fn item(mut self, child: impl IntoView<'a>, item: impl FnOnce(<Self::Layout as Arrangement>::Item<'a>) -> <Self::Layout as Arrangement>::Item<'a>) -> Self {
        let item = item(ItemBuilder::empty()).into_spec();
        self.children_mut().push(Child::with_item(child.into_view(), item));
        self
    }

    /// Add `child` out of the flow, placed alone by its insets in this
    /// element's padding box (CSS `position: absolute`), in any arrangement:
    /// `.overlay(close, |at| at.top_2().right_2())`.
    #[inline(always)]
    fn overlay(mut self, child: impl IntoView<'a>, item: impl FnOnce(OverlayItem<'a>) -> OverlayItem<'a>) -> Self {
        let item = item(OverlayItem::out_of_flow()).into_spec();
        self.children_mut().push(Child::with_item(child.into_view(), item));
        self
    }
}

impl<'a, L: Arrangement> ParentElement<'a> for Div<'a, L> {
    type Layout = L;

    #[inline(always)]
    fn children_mut(&mut self) -> &mut Vec<Child<'a>> {
        &mut self.el.children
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
    fn div_mut(&mut self) -> &mut Element<'a>;

    /// An id: say that something refers to this element (delegation,
    /// focus and scroll targets, tests). Its path is the enclosing
    /// [`id_scope`](crate::view::id_scope)s' keys, then `key`.
    #[inline(always)]
    fn id(mut self, key: impl IdKey) -> Self {
        self.div_mut().id = Some(IdSpec::Key(crate::name::intern(&key)));
        self
    }

    /// A kit part's id: `key` under the nearest element with an id, so a
    /// component's parts follow whatever id its owner has.
    #[inline(always)]
    fn part(mut self, key: impl IdKey) -> Self {
        self.div_mut().id = Some(IdSpec::Part(crate::name::intern(&key)));
        self
    }

    /// A whole id path, as it is.
    #[inline(always)]
    fn id_path(mut self, id: Id) -> Self {
        self.div_mut().id = Some(IdSpec::Path(id));
        self
    }

    /// Run `handler` when a key bound to `action` is pressed while focus is
    /// here or inside (or, with nothing focused, anywhere in the window).
    #[inline(always)]
    fn on_action(mut self, action: impl crate::keymap::Action, handler: impl Fn() + 'a) -> Self {
        self.div_mut().handlers.actions.push((crate::name::intern(&action), Box::new(handler)));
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

    /// The element's accessible name, when its text does not say it. A
    /// message's text (`msg(…)`) records the message, as
    /// [`aria_label_message`](Self::aria_label_message) does; text from a
    /// closure is read once, untracked.
    #[inline(always)]
    fn aria_label(mut self, label: impl crate::view::IntoText<'a>) -> Self {
        let crate::view::TextSource(kind) = label.into_text();
        let (label, message) = match kind {
            crate::view::TextKind::Static(text) => (text, None),
            crate::view::TextKind::Message(name, text) => (text, Some(name)),
            crate::view::TextKind::Dynamic(read) => (Text::Owned(crate::reactive::untrack(|| read.with(|text: &str| String::from(text)))), None),
        };
        self.div_mut().aria_text.get_or_insert_with(Default::default).label = Some(label);
        if let Some(name) = message {
            self.div_mut().semantics.get_or_insert_with(Default::default).label_message = Some(name);
        }
        self
    }

    /// The element's accessible name, from a message: tests and scripts
    /// name it by its key (`Role::Button.named(IssueMsg::Refresh)`).
    #[inline(always)]
    fn aria_label_message(mut self, message: impl crate::name::Message) -> Self {
        self.div_mut().aria_text.get_or_insert_with(Default::default).label = Some(Text::Owned(crate::strings::text(&message)));
        self.div_mut().semantics.get_or_insert_with(Default::default).label_message = Some(crate::name::intern(&message));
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

    /// A style while `condition` holds (`crate::condition`): the
    /// element's own state (`State::Checked`, an app's `StateKey`), a
    /// group's or a peer's (`State::group(..)`, `State::peer(..)`), its
    /// subtree's (`State::has(..)`), or a container's size
    /// (`Pane::Sidebar.width_below(240.0)`). Later conditions win.
    #[inline(always)]
    fn when_state(mut self, condition: impl Into<crate::condition::Condition>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.div_mut().add_condition(condition.into(), f);
        self
    }

    /// A style while preference `key` is on (`Pref::ReducedMotion`, an
    /// app's `Density::Compact`).
    #[inline(always)]
    fn when_pref(mut self, key: impl crate::name::PrefKey, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.div_mut().add_condition(crate::condition::Condition::pref(key), f);
        self
    }

    /// A style while the nearest container passes `query`
    /// (`Pane::Sidebar.width_below(240.0)`, `AnyContainer.width_at_least(600.0)`).
    #[inline(always)]
    fn when_container(mut self, query: crate::condition::ContainerQuery, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.div_mut().add_condition(query.into(), f);
        self
    }

    /// Ease `props` when they change, over `motion`'s duration (a motion
    /// token, retuned by the theme and reduced motion), as CSS
    /// `transition` does: `.transition(Props::OPACITY | Props::TRANSFORM,
    /// Motion::Normal)`.
    #[inline(always)]
    fn transition(mut self, props: crate::motion::Props, motion: crate::motion::Motion) -> Self {
        self.div_mut().transition = Some((props, motion));
        self
    }

    /// Set an app's own state on the element (`.state(Drop::Over,
    /// hovering)`), for its styles and its groups', peers' and ancestors'
    /// (`State::has`). The kit's states have their own setters
    /// (`.checked`, `.expanded`, …) or go through [`State`](crate::a11y::State)
    /// here too.
    #[inline(always)]
    fn state(mut self, key: impl crate::name::StateKey, on: impl IntoProp<'a, bool>) -> Self {
        let on = on.into_prop();
        match (&key as &dyn core::any::Any).downcast_ref::<crate::a11y::State>() {
            Some(state) => self.div_mut().states.push((*state, on)),
            None => self.div_mut().app_states.push((crate::condition::state_bit(&key), on)),
        }
        self
    }

    /// Name the element as a peer: later siblings style themselves by its
    /// states (`State::peer(Field::Email, State::Invalid)`).
    #[inline(always)]
    fn peer(mut self, name: impl crate::name::PeerKey) -> Self {
        self.div_mut().names.get_or_insert_with(Default::default).0 = Some(crate::name::intern(&name));
        self
    }

    /// Name the element as a container for size conditions inside it.
    #[inline(always)]
    fn container(mut self, name: impl crate::name::ContainerKey) -> Self {
        self.div_mut().names.get_or_insert_with(Default::default).1 = Some(crate::name::intern(&name));
        self
    }

    /// The style while the pointer is over the element: `when_state(State::Hover, …)`.
    #[inline(always)]
    fn hover(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when_state(crate::a11y::State::Hover, f)
    }

    /// The style while the element is pressed: `when_state(State::Pressed, …)`.
    #[inline(always)]
    fn active(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when_state(crate::a11y::State::Pressed, f)
    }

    /// The style while the element has focus: `when_state(State::Focus, …)`.
    #[inline(always)]
    fn focus(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when_state(crate::a11y::State::Focus, f)
    }

    /// A style while focus is on this element or inside it (CSS
    /// `:focus-within`): `when_state(State::FocusWithin, …)`.
    #[inline(always)]
    fn focus_within(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when_state(crate::a11y::State::FocusWithin, f)
    }

    /// A style while focus is anywhere in group `name` (Tailwind's
    /// `group-focus-within`).
    #[inline(always)]
    fn group_focus_within(self, name: impl crate::name::GroupKey, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when_state(crate::a11y::State::group(name, crate::a11y::State::FocusWithin), f)
    }

    /// Name a group, whose states its descendants can style with
    /// `State::group(name, state)` (and `group_hover`, …).
    #[inline(always)]
    fn group(mut self, name: impl crate::name::GroupKey) -> Self {
        self.div_mut().group = Some(crate::name::intern(&name));
        self
    }

    #[inline(always)]
    fn group_hover(self, name: impl crate::name::GroupKey, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when_state(crate::a11y::State::group(name, crate::a11y::State::Hover), f)
    }

    #[inline(always)]
    fn group_active(self, name: impl crate::name::GroupKey, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when_state(crate::a11y::State::group(name, crate::a11y::State::Pressed), f)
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

impl<'a> InteractiveElement<'a> for Element<'a> {
    #[inline(always)]
    fn div_mut(&mut self) -> &mut Element<'a> {
        self
    }
}

impl<'a, L: Arrangement> InteractiveElement<'a> for Div<'a, L> {
    #[inline(always)]
    fn div_mut(&mut self) -> &mut Element<'a> {
        &mut self.el
    }
}

