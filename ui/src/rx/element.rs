//! Views and elements: `View`, `IntoView`, the `Element` builder and the
//! functions that make elements (`div`, `text`, `label`, `msg`, ...).

#[allow(unused_imports)]
use super::*;

// ---------------------------------------------------------------------------
// Views

/// Text that follows cells: a rule giving a [`Text`](super::Text) in `cx`.
pub type TextFn<'b> = Box<dyn Fn(&Ctx<'b>) -> super::Text + 'b>;

// Dispatch while the callback still has its application type. By the time
// a rule reaches a binding family, unrelated builders share one dyn Fn type.
pub(super) fn boxed_rule<'b, T>(f: impl Fn(&Ctx<'b>) -> T + 'b) -> Box<dyn Fn(&Ctx<'b>) -> T + 'b> {
    Box::new(move |cx| craft_planes::hot::call(|| f(cx)))
}

/// A fixed text's rule: its words; a message's, translated again when the
/// locale changes.
pub(crate) fn fixed_text<'b>(text: super::Text) -> TextFn<'b> {
    if text.translates() {
        Box::new(move |cx| {
            // The locale (a setting) and the strings (the app's).
            super::env::track(cx, super::env::Env::Settings);
            super::env::track(cx, super::env::Env::App);
            text.translated().unwrap_or_else(|| text.clone())
        })
    } else {
        Box::new(move |_| text.clone())
    }
}

/// A rule can return a message built earlier, for example a cloned
/// option label. Resolve it in the binding's current language as well.
fn built_text<'b, T: Into<super::Text>>(f: impl Fn(&Ctx<'b>) -> T + 'b) -> TextFn<'b> {
    Box::new(move |cx| {
        let text: super::Text = craft_planes::hot::call(|| f(cx).into());
        if text.translates() {
            super::env::track(cx, super::env::Env::Settings);
            super::env::track(cx, super::env::Env::App);
            text.refreshed().unwrap_or(text)
        } else { text }
    })
}

/// Leave fixed data directly on the node. Only messages and explicit
/// rules need a binding for their accessible text.
pub(super) fn semantic_text(fixed: Option<super::Text>, rule: Option<TextFn<'_>>) -> (Option<String>, Option<TextFn<'_>>) {
    match (fixed, rule) {
        (_, Some(rule)) => (None, Some(rule)),
        (Some(text), None) if text.translates() => (None, Some(fixed_text(text))),
        (text, None) => (text.map(super::Text::into_words), None),
    }
}

/// A text element's words: a rule that builds them ([`text`]), or one
/// that reads the user's words by reference ([`text_of`]).
pub(crate) enum TextRule<'b> {
    Built(TextFn<'b>),
    /// The same words every time (`label("...")`): built as `Built` is,
    /// but known not to vary (a template's rows share it: `holes`).
    Fixed(Box<super::Text>),
    Borrowed(Box<dyn for<'a> Fn(&'a Ctx<'b>) -> &'a str + 'b>),
}

/// What a component returns: an element, a component, a region of rows
/// ([`for_each`], [`show`], [`switch`]), a portal or a scope.
///
/// A view takes the style helpers as an element does. Its style goes to
/// the elements it puts in its parent, over their own: an element's to
/// itself, a component's to the element it returns, a region's to each
/// row's top elements (a branch's to whichever branch shows), a portal's
/// to its top elements in the overlay.
///
/// ```
/// use craft_ui::prelude::*;
/// let app = Harness::rx(300.0, 100.0, |_| {
///     row().child(show(|_| true).then(|_| label(Text::untranslated("Search")).into()).w(px(120.0))).into()
/// });
/// assert_eq!(app.texts(), ["Search"]);
/// ```
pub struct View<'b>(pub(crate) Inner<'b>);

/// Something that can be a child: an element, a component, text, or a
/// type of the app's own that implements it. It exists for its error: a child of
/// the wrong type is named, with what would do instead, rather than an
/// `Into` bound deep in a builder chain (sheet row 81).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a view, so it cannot be a child",
    label = "this child's type is `{Self}`",
    note = "a child is an element (`column()`, `label(..)`, `text(|cx| ..)`), a component (`Button::new(..)`), or text: `M::Save` for a message, `Text::data(..)` for the user's words, or `Text::untranslated(\"..\")` for English not yet a message",
    note = "implement Component for a mountable value or From<YourType> for View"
)]
pub trait IntoView<'b> {
    /// This value as a view, ready to be a child.
    fn into_view(self) -> View<'b>;

    /// Hide this view without losing its mounted state. A fixed true
    /// flag leaves the view unchanged. For lazy mounting use `show`.
    fn visible_if(self, shown: impl super::components::IntoFlag<'b>) -> View<'b>
    where Self: Sized {
        let view = self.into_view();
        match shown.into_flag() {
            super::components::Prop::Const(true) => view,
            super::components::Prop::Const(false) => view.hidden_unless(|_| false),
            super::components::Prop::Rule(shown) => view.hidden_unless(shown),
        }
    }
}



/// A mountable component: a function of the mounting context, or ordinary
/// Rust state with a default presentation. By default, conversion defers
/// construction until mounting without adding another reactive scope.
///
/// Constructor-owned state may survive remounts; state made here belongs
/// to the mounting scope. Handles may be exposed to callers as fields
/// or methods, exactly like ordinary Rust data.
///
/// ```
/// use craft_ui::prelude::*;
/// struct Counter<'b>(Input<'b, i32>);
/// impl<'b> Component<'b> for Counter<'b> {
///     fn view(self, _: &mut Ui<'b>) -> impl IntoView<'b> {
///         text(move |cx| Text::data(cx[self.0].to_string()))
///     }
/// }
/// let app = Harness::rx(200.0, 100.0, |cx| Counter(cx.input(42)).into());
/// assert!(app.exists("42"));
/// ```
pub trait Component<'b>: Sized {
    /// Build the component in its mounting scope.
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b>;

    /// Convert this component for use as a child. The default calls
    /// [`view`](Self::view) once the mounting context is available.
    /// Components that need no context can return their view directly,
    /// avoiding a boxed callback and keeping elements usable in row templates.
    /// In that case, delegate `view` to this method for the same presentation.
    fn into_component_view(self) -> View<'b> where Self: 'b {
        super::view(move |cx| self.view(cx).into_view())
    }
}

impl<'b, F, V> Component<'b> for F
where F: FnOnce(&mut Ui<'b>) -> V, V: IntoView<'b> {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> { self(cx) }
}

/// A one-shot view factory that can capture state from a particular scope.
/// Rust can infer the result scope from a single input. The mutable borrow
/// of the mounting context ends as soon as the factory returns.
///
/// ```
/// use craft_ui::prelude::*;
/// fn title(value: Input<String>) -> impl ScopedViewBuilder {
///     move |_| text_of(move |cx| &cx[value]).into()
/// }
/// let app = Harness::rx(240., 100., |cx| {
///     let value = cx.input(String::from("Notes"));
///     column().child(title(value)).into()
/// });
/// assert!(app.exists("Notes"));
/// ```
pub trait ScopedViewBuilder<'b>: FnOnce(&mut Ui<'b>) -> View<'b> + 'b {}

impl<'b, F> ScopedViewBuilder<'b> for F where F: FnOnce(&mut Ui<'b>) -> View<'b> + 'b {}

/// A one-shot view factory that can mount in any scope. Capture owned
/// data and create reactive handles inside the closure. The existing
/// [`Component`] implementation for functions handles mounting.
///
/// ```
/// use craft_ui::prelude::*;
/// fn counter(initial: u32) -> impl ViewBuilder {
///     move |cx| {
///         let count = cx.input(initial);
///         text(move |cx| Text::data(cx[count].to_string())).into()
///     }
/// }
/// let app = Harness::component(240., 100., counter(42));
/// assert!(app.exists("42"));
/// ```
///
/// A handle borrowed from an existing scope cannot be used in every
/// possible scope. Use [`ScopedViewBuilder`] for that case.
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// fn escape(value: Input<String>) -> impl ViewBuilder {
///     move |_| text_of(move |cx| &cx[value]).into()
/// }
/// ```
pub trait ViewBuilder: for<'b> ScopedViewBuilder<'b> {}

impl<F> ViewBuilder for F where F: for<'b> ScopedViewBuilder<'b> {}

impl<'b, C: Component<'b> + 'b> From<C> for View<'b> {
    fn from(component: C) -> Self {
        component.into_component_view()
    }
}

impl<'b, T: Into<View<'b>>> IntoView<'b> for T {
    fn into_view(self) -> View<'b> { self.into() }
}

impl From<()> for View<'_> {
    fn from(_: ()) -> Self { Self::empty() }
}
impl<'b, V: IntoView<'b>> From<Option<V>> for View<'b> {
    fn from(value: Option<V>) -> Self { value.map(IntoView::into_view).unwrap_or_else(Self::empty) }
}
impl<'b, V: IntoView<'b>> From<Vec<V>> for View<'b> {
    fn from(values: Vec<V>) -> Self { Self(Inner::Many(values.into_iter().map(IntoView::into_view).collect())) }
}
impl<'b, V: IntoView<'b>, const N: usize> From<[V; N]> for View<'b> {
    fn from(values: [V; N]) -> Self { Self(Inner::Many(values.into_iter().map(IntoView::into_view).collect())) }
}

pub(crate) enum Inner<'b> {
    Empty,
    Element(Box<Element<'b>>),
    /// A keyed region: mounts itself under its anchor.
    Keyed(Box<dyn FnOnce(&mut Ui<'b>, El, El) + 'b>),
    /// Elements it makes itself under its parent (a template's row).
    Placed(Box<dyn FnOnce(&mut Ui<'b>, El) + 'b>),
    /// A component, called in the scope it mounts in.
    Component(Box<dyn FnOnce(&mut Ui<'b>) -> View<'b> + 'b>),
    /// A view mounted in the overlay layer, above the window's content.
    Portal(Box<View<'b>>),
    /// A view whose ids are under `Id`.
    IdScope(crate::name::NameId, Box<View<'b>>),
    /// A view with these contexts (`env::refine(env::Design, ..)`).
    Contexts(Contexts, Box<View<'b>>),
    /// A view with a value provided ([`provide`]).
    Provided(core::any::TypeId, Rc<dyn core::any::Any>, Box<View<'b>>),
    /// Views side by side where this one stands, with no element of their
    /// own: what a boundary with two branches returns.
    Many(Vec<View<'b>>),
    /// A view given a style ([`View`]'s `Styled`) that is not an element
    /// itself: each element it puts in its parent takes the style.
    Styled(Box<StyleRefinement>, Box<View<'b>>),
}

impl Styled for View<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        if !matches!(self.0, Inner::Element(_) | Inner::Styled(..)) {
            let view = core::mem::replace(&mut self.0, Inner::Empty);
            self.0 = Inner::Styled(Box::default(), Box::new(View(view)));
        }
        match &mut self.0 {
            Inner::Element(element) => &mut element.style,
            Inner::Styled(style, _) => style,
            _ => unreachable!("styled above"),
        }
    }
}

impl<'b> View<'b> {
    /// This view with `value` as `key`'s value, for it and everything
    /// below it (`env::get(cx, key)` reads it): rows and portals mounted
    /// later included.
    ///
    /// ```
    /// use craft_ui::prelude::*;
    /// struct Density;
    /// impl env::EnvKey for Density { type Value = f32; fn default() -> f32 { 8.0 } }
    /// let app = Harness::rx(200.0, 100.0, |_| {
    ///     view(|_| text(|cx| Text::data(format!("{}", env::get(cx, Density))))).provide(Density, 2.0)
    /// });
    /// assert_eq!(app.texts(), ["2"]);
    /// ```
    pub fn provide<K: crate::env::EnvKey>(self, key: K, value: K::Value) -> View<'b> {
        crate::env::provide(key, value, move |_| self)
    }
    /// This view with `key`'s value following `rule`: what reads it below
    /// runs again when the rule's value changes.
    pub fn provide_rule<K: crate::env::EnvKey>(self, key: K, rule: impl Fn(&Ctx<'b>) -> K::Value + 'b) -> View<'b>
    where K::Value: PartialEq {
        crate::env::provide_rule(key, rule, move |_| self)
    }
    /// This view with `key`'s value refined by `edit` over the value above:
    /// a recipe for a component's looks (`env::Looks::<looks::Select>::KEY`),
    /// a theme edit, a translation.
    pub fn refine<K: crate::env::EnvKey>(self, key: K, edit: impl crate::env::Refine<K>) -> View<'b> {
        crate::env::refine(key, edit, move |_| self)
    }
    /// A view that shows nothing.
    pub fn empty() -> Self { View(Inner::Empty) }
    /// `style` over each element this view puts in its parent, where they
    /// are known now (elements, views side by side); else kept for when it
    /// mounts.
    pub(crate) fn styled_tops(self, style: &StyleRefinement) -> View<'b> {
        match self.0 {
            Inner::Empty => View(Inner::Empty),
            Inner::Element(mut element) => { element.take_app_style(style); View(Inner::Element(element)) }
            Inner::Many(views) => View(Inner::Many(views.into_iter().map(|view| view.styled_tops(style)).collect())),
            Inner::Styled(mut own, view) => { own.refine(style); view.styled_tops(&own) }
            other => View(Inner::Styled(Box::new(style.clone()), Box::new(View(other)))),
        }
    }
    /// Hidden while `shown` does not hold, kept mounted (its state kept):
    /// an element hides itself; other views get a box to hide.
    pub(crate) fn hidden_unless(self, shown: impl Fn(&Ctx<'b>) -> bool + 'b) -> View<'b> {
        match self.0 {
            Inner::Element(element) => element.style_with(move |cx, s| if shown(cx) { s } else { s.hidden() }).into(),
            other => div().style_with(move |cx, s| if shown(cx) { s } else { s.hidden() }).child(View(other)).into(),
        }
    }
}

/// An app gave this element its own background (a component's `.bg(..)`):
/// the backgrounds its states set (the kit's hover, pressed, selected)
/// become tints of the app's color instead of replacing it.
pub(crate) fn tint_states(conditions: &mut [(crate::condition::Condition, StyleRefinement)]) {
    let pressed = crate::condition::Condition::from(crate::a11y::State::Pressed);
    for (condition, style) in conditions.iter_mut() {
        if style.bg.is_some() {
            style.bg = None;
            let amount = if *condition == pressed { 0.16 } else { 0.08 };
            style.rare.get_or_insert_with(Default::default).tint = Some(crate::style::Tint::Contrast(amount));
        }
    }
}

/// Moves the conditional layers `base` carries (from a component's or a
/// look's `.when`) into `conditions`, after the element's own: a layer
/// under a condition it already has refines that one's style.
pub(crate) fn take_layers(conditions: &mut Vec<(crate::condition::Condition, StyleRefinement)>, base: &mut StyleRefinement) {
    for (condition, style) in base.take_layers() {
        match conditions.iter_mut().find(|(known, _)| *known == condition) {
            Some((_, known)) => known.refine(&style),
            None => conditions.push((condition, style)),
        }
    }
}

/// An element: style it with the usual builders (`Styled`).
///
/// # Style precedence
///
/// An element's style is built in layers, each over the ones before it,
/// so a later layer wins where both set a field:
///
/// 1. its recipe's look (`.look(..)`), then its own builder calls
///    (`.bg(..)`, `.style(..)`), in the order written;
/// 2. its reactive styles (`.style_with(..)`), in the order written;
/// 3. its conditions while they hold (`.when(condition, ..)`: a group's
///    state, a preference, a container, combinations), in the order
///    written;
/// 4. its own hover, focus and pressed styles (`.when(State::Hover, ..)`,
///    `State::Focus`, `State::Pressed`), in that order wherever they are
///    written: pressed over focus over hover, all over the rest.
///
/// A transition then eases the result. There is no specificity: the order
/// above is the whole rule. The inspector (`Harness::inspect`) lists an
/// element's layers in this order, with where each was set.
pub struct Element<'b> {
    pub(crate) kind: NodeKind,
    /// Where it was built: its builder's caller (`#[track_caller]`), kept
    /// by the graph only while the inspector records sites.
    pub(crate) made_at: &'static core::panic::Location<'static>,
    /// A text element's text ([`text`]).
    pub(crate) text: Option<TextRule<'b>>,
    /// Properties eased when they change, and over what.
    pub(crate) transition: Option<(crate::motion::Props, crate::motion::Motion)>,
    /// The app's own states (`Names<kind::State>`) by bit, and when each is on.
    pub(crate) app_states: Vec<(u32, Box<dyn Fn(&Ctx<'b>) -> bool + 'b>)>,
    /// How it arranges its children (`grid()`: a grid), for a switch.
    pub(crate) arrangement: crate::view::arrange::Kind,
    /// Whether its id is a kit part's: under the nearest ancestor with an
    /// id (or, in a portal, the portal's owner), not under the id scope.
    pub(crate) part: bool,
    /// Styles under conditions on the graph's state (a group's hover, a
    /// peer's check, a layout fact, a container's size), in order.
    pub(crate) conditions: Vec<(crate::condition::Condition, StyleRefinement)>,
    /// Its group, peer and container names, for others' conditions.
    pub(crate) names: [Option<crate::name::NameId>; 3],
    pub(crate) style: StyleRefinement,
    /// Style that follows cells: applied over `style` whenever it changes.
    pub(crate) reactive: Vec<Box<dyn Fn(&Ctx<'b>, StyleRefinement) -> StyleRefinement + 'b>>,
    /// Its id's last segment, under the id scope it mounts in ([`id_scope`]).
    pub(crate) id: Option<crate::name::NameId>,
    /// Each handler, bound to the element's scope when it mounts.
    pub(crate) handlers: Vec<Bind<'b>>,
    pub(crate) focusable: bool,
    pub(crate) tab_stop: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    /// The cell its laid-out bounds go to.
    pub(crate) bounds: Option<Box<(Derived<'b, crate::paint::Bounds>, bool)>>,
    /// The slot that holds it while it is mounted.
    pub(crate) node_ref: Option<Input<'b, Option<crate::view::ElementRef>>>,
    /// The recipe's look it was given, and its style right after (only
    /// while the inspector records layers).
    pub(crate) recipe: Option<Box<(Option<crate::recipe::LookSource>, StyleRefinement, StyleRefinement)>>,
    /// Arrow keys move focus spatially inside it (`arrow_navigation`).
    pub(crate) arrows: bool,
    /// States assistive technology and styles read (disabled, selected…),
    /// each following cells.
    pub(crate) flags: Vec<(crate::a11y::State, Box<dyn Fn(&Ctx<'b>) -> bool + 'b>)>,
    /// What assistive technology reads: role, name, description, link, value, live region.
    pub(crate) semantics: Option<Box<Semantics<'b>>>,
    /// Being an overlay or a focus scope: where it is placed, what dismisses it, when it is inert.
    pub(crate) overlay: Option<Box<Overlay<'b>>>,
    /// Scrolling: on which axes, and the cell holding its offset.
    pub(crate) scrolling: Option<Box<Scrolling<'b>>>,
    /// What it draws besides its box: an icon, an image, a canvas painter, styled text runs.
    pub(crate) drawing: Option<Box<Drawing<'b>>>,
    pub(crate) children: Vec<View<'b>>,
    /// What it is put under once it is a view: values provided to it and
    /// below (`.provide`, `.provide_rule`, `.refine`), first given innermost.
    pub(crate) wraps: Option<Box<Vec<Box<dyn FnOnce(View<'b>) -> View<'b> + 'b>>>>,
}

/// What assistive technology reads: role, name, description, link, value, live region. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Semantics<'b> {
    /// Its role, name and link address for assistive technology.
    pub(crate) role: Option<crate::a11y::Role>,
    pub(crate) label: Option<super::Text>,
    /// What assistive technology reads after the name (`aria-description`).
    pub(crate) description: Option<super::Text>,
    /// What kind of thing it is, in words (`aria-roledescription`).
    pub(crate) role_description: Option<super::Text>,
    /// A live region (`live`).
    pub(crate) live: bool,
    pub(crate) href: Option<String>,
    /// A range's value, minimum and maximum, following cells.
    pub(crate) value: Option<Box<dyn Fn(&Ctx<'b>) -> Option<[f32; 3]> + 'b>>,
    /// Its value as text, for assistive technology.
    pub(crate) value_text: Option<Box<dyn Fn(&Ctx<'b>) -> super::Text + 'b>>,
    pub(crate) controls: Option<Box<dyn Fn(&Ctx<'b>) -> Option<crate::view::ElementRef> + 'b>>,
    pub(crate) label_source: Option<Box<dyn Fn(&Ctx<'b>) -> [Option<crate::view::ElementRef>; 2] + 'b>>,
    pub(crate) description_source: Option<Box<dyn Fn(&Ctx<'b>) -> [Option<crate::view::ElementRef>; 2] + 'b>>,
    pub(crate) details_source: Option<Box<dyn Fn(&Ctx<'b>) -> Option<crate::view::ElementRef> + 'b>>,
    /// Its description, following cells (`aria_description_with`).
    pub(crate) description_rule: Option<Box<dyn Fn(&Ctx<'b>) -> super::Text + 'b>>,
    /// Its name, following cells (`aria_label_with`).
    pub(crate) label_rule: Option<Box<dyn Fn(&Ctx<'b>) -> super::Text + 'b>>,
    /// Its place in its set and the set's size, following cells
    /// (`aria_set_position_with`).
    pub(crate) set_position_rule: Option<Box<dyn Fn(&Ctx<'b>) -> Option<(usize, usize)> + 'b>>,
    /// Where it stands in a tree or a grid, following cells
    /// (`aria_structure_with`).
    pub(crate) structure_rule: Option<Box<dyn Fn(&Ctx<'b>) -> crate::a11y::Structure + 'b>>,
    /// What it declares once: orientation, level, step, place in its set,
    /// why it declines focus.
    pub(crate) declared: crate::a11y::Declared,
}

/// A data drag owns a preview only while captured. Keep these builders off
/// ordinary elements, and the pointer position separate from the payload.
#[derive(Default)]
pub(super) struct DragSource<'b> {
    data: Vec<Box<dyn Fn(&Ctx<'b>) -> crate::events::DragData + 'b>>,
    preview: Option<super::drag::PreviewContent<'b, crate::events::DragData>>,
}

impl<'b> super::drag::DragPreview<'b> for Element<'b> {
    type Item = crate::events::DragData;

    fn preview_slot(&mut self) -> &mut Option<super::drag::PreviewContent<'b, Self::Item>> {
        &mut self.overlay_part().drag.get_or_insert_with(Default::default).preview
    }
}

impl<'b> DragSource<'b> {
    pub(super) fn attach(
        self, cx: &mut Ui<'b>, handlers: &mut crate::events::Handlers<'static>,
        capture: Option<&'b super::template::Capture>,
    ) {
        use crate::events::SourceDrag;
        let DragSource { data, preview } = self;
        if data.is_empty() { return; }
        let parent = cx.this();
        let custom = preview.is_some();
        let active = cx.alloc(core::cell::Cell::new(None::<(Child<'b>, (f32, f32))>));
        let point = cx.input((0.0, 0.0));
        let clear = cx.handler(move |cx, _: &()| {
            if let Some((child, _)) = active.take() {
                if let Some(capture) = capture { capture.end(); }
                cx.dispose(child);
            }
        });
        let handler = cx.handler(move |cx, event: &SourceDrag| {
            if let Some(slot) = &event.start {
                for offer in &data { slot.set(offer(cx)); }
                // A template shares this handler between rows. Capture the
                // pressed element, never a hit under the moving pointer.
                // Show the displayed name, not private data such as paths.
                let Some((source, bounds, title)) = graph::with(|g| {
                    let source = g.pointer.drag.as_ref()?.source;
                    Some((source, g.bounds(source)?, if custom { String::new() } else { g.text_content(source) }))
                }).flatten() else { return };
                if !crate::events::after_pointer_press(clear) { return; }
                let (size, (dx, dy)) = super::drag::preview_geometry(bounds, event.from, custom);
                cx[point] = (event.point.0 - dx, event.point.1 - dy);
                let row = super::template::current();
                // Give just the gesture a scope. A retiring row can dispose
                // its preview's bindings before any read of the removed key.
                let (child, ()) = super::scope_raw(cx, parent, |scoped| {
                    let sub = super::sub(scoped).nested();
                    let content = preview.as_ref().zip(slot.0.borrow().as_ref()).map(|(render, item)|
                        row.preview(|| render(sub, core::slice::from_ref(item))));
                    let layer = super::drag::preview_layer(point.within(), content, Text::data(title), Some(size));
                    super::mount::mount_view(sub, layer, source);
                });
                active.set(Some((child, (dx, dy))));
                if let Some(capture) = capture { capture.begin(row, clear); }
            } else if let Some((_, (dx, dy))) = active.get() {
                cx[point] = (event.point.0 - dx, event.point.1 - dy);
            }
        });
        handlers.drag = Some(Box::new(move |event| call(handler, event)));
    }
}

/// Being an overlay or a focus scope: where it is placed, what dismisses it, when it is inert. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Overlay<'b> {
    pub(super) drag: Option<Box<DragSource<'b>>>,
    /// Where it is placed in the overlay layer: next to an element, or in
    /// the window's center.
    pub(crate) anchor: Option<(Option<Input<'b, Option<crate::view::ElementRef>>>, crate::graph::Placement, f32)>,
    /// A point the overlay is placed at instead of an element.
    pub(crate) anchor_point: Option<super::components::Binding<'b, (f32, f32)>>,
    /// Whether it is a focus scope: focus enters it when it opens and
    /// returns when it goes; `true` keeps Tab inside (a modal).
    pub(crate) modal: Option<crate::graph::FocusScope>,
    pub(crate) initial_focus: Option<crate::name::NameId>,
    pub(crate) restore_target: Option<Input<'b, Option<crate::view::ElementRef>>>,
    pub(crate) restore_callback: Option<crate::focus::RestoreCallback>,
    /// What an outside press or Escape does (an overlay's).
    pub(crate) dismiss: Option<Box<dyn Fn(&mut Ui<'b>, crate::events::DismissCause) + 'b>>,
    /// While it holds: no pointer, focus or reading (a dialog leaving).
    pub(crate) inert: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
}

/// Scrolling: on which axes, and the cell holding its offset. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Scrolling<'b> {
    /// Whether it scrolls, on each axis, and the cell holding its offset.
    pub(crate) scroll: Option<(bool, bool)>,
    pub(crate) scroll_offset: Option<super::components::Binding<'b, (f32, f32)>>,
    /// The cell told how far it can scroll on each axis.
    pub(crate) scroll_range: Option<Derived<'b, (f32, f32)>>,
}

/// What it draws besides its box: an icon, an image, a canvas painter, styled text runs, update flashes over its subtree. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Drawing<'b> {
    /// An icon's path, its right-to-left path, stroke width, and fill.
    pub(crate) icon: Option<(&'static str, Option<&'static str>, f32, bool)>,
    /// The image it shows (`image`).
    pub(crate) image: Option<crate::image::ImageId>,
    /// Paints the element from cells it reads (its size, the clock).
    pub(crate) canvas: Option<Box<dyn Fn(&Ctx<'b>, &mut crate::paint::Canvas, crate::paint::Bounds) + 'b>>,
    /// Whether updates in its subtree flash (`flash_updates`).
    pub(crate) flash: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
}

impl<'b> Element<'b> {
    /// Its semantics part, made on first use.
    pub(crate) fn semantics_part(&mut self) -> &mut Semantics<'b> { self.semantics.get_or_insert_with(Default::default) }

    /// Its overlay part, made on first use.
    pub(crate) fn overlay_part(&mut self) -> &mut Overlay<'b> { self.overlay.get_or_insert_with(Default::default) }

    /// Its scrolling part, made on first use.
    pub(crate) fn scrolling_part(&mut self) -> &mut Scrolling<'b> { self.scrolling.get_or_insert_with(Default::default) }

    /// Its drawing part, made on first use.
    pub(crate) fn drawing_part(&mut self) -> &mut Drawing<'b> { self.drawing.get_or_insert_with(Default::default) }
}

pub(super) const HOVER: usize = 0;
pub(super) const FOCUS: usize = 1;
pub(super) const ACTIVE: usize = 2;

/// The condition a hover, focus or pressed style is.
fn state_condition(slot: usize) -> crate::condition::Condition {
    use crate::a11y::State;
    use crate::condition::Condition;
    match slot {
        HOVER => Condition::from(State::Hover),
        FOCUS => Condition::from(State::Focus),
        _ => Condition::from(State::Pressed),
    }
}

/// Where a condition sorts among an element's style layers: its other
/// conditions in the order given, then its hover, focus and pressed styles,
/// which override them.
pub(super) fn layer_rank(condition: &crate::condition::Condition) -> usize {
    (0..3).find(|&slot| state_condition(slot) == *condition).map_or(0, |slot| slot + 1)
}

/// Registers one of an element's handlers when it mounts: an engine
/// handler of the mounting scope, and a closure over its id in the table the
/// graph owns.
pub(super) type Bind<'b> = Box<dyn FnOnce(&mut crate::events::Handlers<'static>, &mut Ui<'b>, Option<crate::view::ElementRef>) + 'b>;

/// Runs a handler in its scope, in a transaction on the root (an event,
/// from the graph). Nothing if the scope has gone.
/// Server state a component owns ([`Ui::resource`]).
pub struct Resource<'b, T: 'static> {
    /// The last value fetched; `None` before the first lands.
    pub value: Input<'b, Option<T>>,
    /// Whether a fetch is in flight.
    pub pending: Input<'b, bool>,
    pub(crate) reloads: Input<'b, u64>,
    /// The action a reload made inside one keeps open until the fetch lands.
    pub(crate) joined: &'b core::cell::Cell<Option<craft_planes::Joined>>,
}

impl<'b, T: 'static> Resource<'b, T> {
    /// Fetches again with the same key. Inside an action ([`Ui::action`])
    /// the action waits for the answer: its optimistic writes stay until
    /// the new value shows.
    pub fn reload<'c>(&self, cx: &mut Ctx<'c>) where 'b: 'c {
        if let Some(joined) = cx.join_action() && let Some(older) = self.joined.replace(Some(joined)) { cx.leave_action(older); }
        cx[self.reloads] += 1;
    }
    /// The value, once a fetch has landed and none is in flight (tracked):
    /// `None` while loading. With a `Result` value, `Some(Err(..))` is the
    /// failed state.
    pub fn loaded<'a, 'c>(&self, cx: &'a Ctx<'c>) -> Option<&'a T> where 'b: 'c {
        if cx[self.pending] { None } else { cx[self.value].as_ref() }
    }
    /// Committed value, including during revalidation.
    pub fn latest<'a, 'c>(&self, cx: &'a Ctx<'c>) -> Option<&'a T> where 'b: 'c {
        cx[self.value].as_ref()
    }
    /// Waiting for the first answer, or for a cleared value.
    pub fn is_loading<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { self.is_fetching(cx) && self.latest(cx).is_none() }
    /// Any outstanding request, including same-key refresh.
    pub fn is_fetching<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { cx[self.pending] }
    /// A replacement key has not yet published its answer.
    pub fn is_pending<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { cx.is_pending(self.value) }
    /// Whether a fetch is in flight (tracked).
    pub fn loading<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { cx[self.pending] }
}

/// Runs the engine handler `id` with `event` (a stale one does nothing).
/// [`call`], for the crate's modules outside the view layer.
pub(crate) fn call_handler<E: Clone + 'static>(id: crate::rx::HandlerId<E>, event: &E) { call(id, event) }

pub(super) fn call<E: Clone + 'static>(id: crate::rx::HandlerId<E>, event: &E) {
    // Called while the root runs (from inside a handler or an effect): run
    // it once the root is done, not never.
    if BUSY.with(|b| b.get()) {
        let event = event.clone();
        // A template's handler runs later as the row it was called for.
        let row = super::template::current();
        QUEUED.with(|q| q.borrow_mut().push(Box::new(move |cx: &mut Ctx<'static>| super::template::in_row(row, || { cx.call(id, &event); }))));
        return;
    }
    with_root(|cx| cx.call(id, event));
}

impl Styled for Element<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// An element is a sequence (a column unless it says `flex_row`) and a
/// container (it aligns its children).
impl crate::style::SequenceStyle for Element<'_> {}
impl crate::style::ContainerStyle for Element<'_> {}

impl<'b> Element<'b> {
    /// Its style, arrangement and children, as a switch's case.
    pub(crate) fn into_case(self) -> (StyleRefinement, crate::view::arrange::Kind, Vec<View<'b>>) {
        (self.style, self.arrangement, self.children)
    }
}
/// A grid's style (`grid_cols`), for an element made with [`grid`].
impl crate::style::GridStyle for Element<'_> {}

/// A grid: children in the cells of its columns (`grid_cols`), row after
/// row.
#[track_caller]
pub fn grid<'b>() -> Element<'b> {
    use crate::style::Styled as _;
    let mut grid = div().op(crate::style::Op::Display(crate::style::Display::Grid));
    grid.arrangement = crate::view::arrange::Kind::Grid;
    grid
}

/// A column: children top to bottom.
#[track_caller]
pub fn column<'b>() -> Element<'b> { div() }

/// A row: children left to right.
#[track_caller]
pub fn row<'b>() -> Element<'b> {
    div().flex_row()
}

/// A box.
#[track_caller]
pub fn div<'b>() -> Element<'b> {
    Element { kind: NodeKind::Box, made_at: core::panic::Location::caller(), text: None, transition: None, arrangement: crate::view::arrange::Kind::Sequence, app_states: Vec::new(), part: false, conditions: Vec::new(), names: [None; 3], style: StyleRefinement::default(), reactive: Vec::new(), id: None, handlers: Vec::new(), focusable: false, tab_stop: None, bounds: None, node_ref: None, recipe: None, arrows: false, flags: Vec::new(), semantics: None, overlay: None, scrolling: None, drawing: None, children: Vec::new(), wraps: None }
}

/// An icon from the kit's set or the app's (`IconKey`): 16 px, in the text
/// color.
/// An icon box drawing `path` (mirrored right to left as `mirrored`).
pub(crate) fn glyph<'b>(path: &'static str, mirrored: Option<&'static str>) -> Element<'b> {
    let mut element = div().size_4();
    element.drawing_part().icon = Some((path, mirrored, 2.0, false));
    element
}

/// An icon from the kit's set or the app's (`IconKey`): 16 px, in the text
/// color.
#[track_caller]
pub fn icon<'b>(key: impl crate::components::IconKey) -> Element<'b> {
    let mut element = div().size_4();
    element.drawing_part().icon = Some((key.path(), key.mirrored(), 2.0, false));
    element
}

/// A box of text that follows `f`: a message (`text(move |cx| M::Count(cx[n]))`),
/// the user's words (`text(move |cx| Text::data(cx[note].title.clone()))`)
/// or runs ([`Text::spans`](super::Text::spans)). A message is recorded
/// with its key, so tests and scripts find it in any language; `f` runs
/// again where it was built (under the same strings and theme) when what
/// it reads changes.
#[track_caller]
pub fn text<'b, T: Into<super::Text>>(f: impl Fn(&Ctx<'b>) -> T + 'b) -> Element<'b> {
    let mut element = div();
    element.kind = NodeKind::Text;
    element.text = Some(TextRule::Built(built_text(f)));
    element
}

/// The user's words, read from cells by reference (`text_of(move |cx|
/// &cx[issue.title])`): data, as `Text::data`, with no copy written at
/// the call. The element keeps one buffer it rewrites when the words
/// change, and copies it into the drawn text only then.
#[track_caller]
pub fn text_of<'b>(f: impl for<'a> Fn(&'a Ctx<'b>) -> &'a str + 'b) -> Element<'b> {
    let mut element = div();
    element.kind = NodeKind::Text;
    element.text = Some(TextRule::Borrowed(Box::new(move |cx| craft_planes::hot::call(|| f(cx)))));
    element
}

/// A style to reuse (a design system's card, a team's toolbar), built with
/// the same methods as an element and applied with `.style(..)`.
pub fn style() -> StyleRefinement {
    StyleRefinement::default()
}

/// Words that do not change once built ([`Text`](super::Text)):
/// `label(M::Save)`, `label(Text::data(name))`. A message is translated
/// again when the locale changes; the user's words stay as given.
#[track_caller]
pub fn label<'b>(words: impl Into<super::Text>) -> Element<'b> { words.into().element() }

/// Empty space that grows into what its sequence has left (an item with
/// `grow(1.0)`): between a title and a row's trailing buttons.
pub fn spacer<'b>() -> Element<'b> {
    use crate::style::Grows;
    use crate::view::arrange::ItemBuilder;
    let mut el = div();
    el.style.refine(&crate::view::arrange::AnyItem::empty().grow(1.0).into_spec().base);
    el
}

/// What [`Element::children`] takes: views, in order. A tuple may mix
/// view types; an array, `Vec`, `Option` or mapped iterator holds one.
/// (Any iterator would overlap tuples under Rust's coherence rules, so a
/// longer chain ends in `.map(..)` or `.collect::<Vec<_>>()`.)
pub trait Children<'b> {
    /// Pushes each view onto `into`, in order.
    fn add_to(self, into: &mut Vec<View<'b>>);
}

impl<'b, V: IntoView<'b>, const N: usize> Children<'b> for [V; N] {
    fn add_to(self, into: &mut Vec<View<'b>>) { into.extend(self.into_iter().map(IntoView::into_view)) }
}
impl<'b, V: IntoView<'b>> Children<'b> for Vec<V> {
    fn add_to(self, into: &mut Vec<View<'b>>) { into.extend(self.into_iter().map(IntoView::into_view)) }
}
impl<'b, V: IntoView<'b>> Children<'b> for Option<V> {
    fn add_to(self, into: &mut Vec<View<'b>>) { into.extend(self.map(IntoView::into_view)) }
}
impl<'b, I: Iterator, F: FnMut(I::Item) -> V, V: IntoView<'b>> Children<'b> for core::iter::Map<I, F> {
    fn add_to(self, into: &mut Vec<View<'b>>) { into.extend(self.map(IntoView::into_view)) }
}

macro_rules! tuple_children {
    ($($v:ident)+) => {
        impl<'b, $($v: IntoView<'b>),+> Children<'b> for ($($v,)+) {
            #[allow(non_snake_case)]
            fn add_to(self, into: &mut Vec<View<'b>>) { let ($($v,)+) = self; $(into.push($v.into_view());)+ }
        }
        impl<'b, $($v: IntoView<'b>),+> From<($($v,)+)> for View<'b> {
            #[allow(non_snake_case)]
            fn from(($($v,)+): ($($v,)+)) -> Self { Self(Inner::Many(alloc::vec![$($v.into_view()),+])) }
        }
    };
}
tuple_children!(A);
tuple_children!(A B);
tuple_children!(A B C);
tuple_children!(A B C D);
tuple_children!(A B C D E);
tuple_children!(A B C D E F);
tuple_children!(A B C D E F G);
tuple_children!(A B C D E F G H);
tuple_children!(A B C D E F G H I);
tuple_children!(A B C D E F G H I J);
tuple_children!(A B C D E F G H I J K);
tuple_children!(A B C D E F G H I J K L);

/// A plain button: a box with the button role, focusable, with a pointer
/// cursor, activated by clicks and the keyboard (`on_click`); its children
/// are its content and name. The kit's styled one is `components::Button`.
#[track_caller]
pub fn button<'b>() -> Element<'b> { div().role(crate::a11y::Role::Button).focusable().cursor_pointer() }

/// Text clipboard behavior for an element that can take focus.
#[derive(Default)]
pub struct Clipboard<'b> {
    text: Option<Box<dyn Fn(&Ctx<'b>) -> Option<String> + 'b>>,
    cut: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    paste: Option<Box<dyn Fn(&mut Ui<'b>, &str) + 'b>>,
}

impl<'b> Clipboard<'b> {
    /// An element with no clipboard actions enabled.
    pub fn new() -> Self { Self::default() }
    /// The text to copy from the focused element. Returns `None` when
    /// there is nothing to put on the clipboard.
    pub fn text(mut self, text: impl Fn(&Ctx<'b>) -> Option<String> + 'b) -> Self {
        self.text = Some(Box::new(text));
        self
    }
    /// Removes the text that a cut puts on the clipboard. Called only
    /// after the text provider has returned nonempty text.
    pub fn on_cut(mut self, cut: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.cut = Some(Box::new(cut));
        self
    }
    /// Receives pasted text while the element has focus.
    pub fn on_paste(mut self, paste: impl Fn(&mut Ui<'b>, &str) + 'b) -> Self {
        self.paste = Some(Box::new(paste));
        self
    }
}

impl<'b> Element<'b> {
    /// Responds to the host's clipboard events while this element has focus.
    pub fn clipboard(mut self, clipboard: Clipboard<'b>) -> Self {
        use crate::events::ClipboardRequest;
        self.handlers.push(Box::new(move |handlers, cx, _| {
            let id = cx.handler(move |cx, request: &ClipboardRequest| match request {
                ClipboardRequest::Read { cut, out } => {
                    if *cut && clipboard.cut.is_none() { return; }
                    let text = clipboard.text.as_ref().and_then(|text| text(cx)).filter(|text| !text.is_empty());
                    if text.is_some() && *cut && let Some(cut) = &clipboard.cut { cut(cx); }
                    *out.borrow_mut() = text;
                }
                ClipboardRequest::Paste(text) => {
                    if let Some(paste) = &clipboard.paste { paste(cx, text); }
                }
            });
            handlers.clipboard = Some(Box::new(move |request| call(id, request)));
        }));
        self
    }

    /// Records `site` as where it was built (a component's caller, not
    /// the line inside the component that makes its element).
    pub(crate) fn made_at(mut self, site: &'static core::panic::Location<'static>) -> Self { self.made_at = site; self }
    /// Adds `child` after its children so far.
    pub fn child(mut self, child: impl IntoView<'b>) -> Self { self.children.push(child.into_view()); self }
    /// Each of `children`, in order: a tuple of views of any types
    /// (`(label(..), spacer(), Button::new(..))`), or an array, `Vec`,
    /// `Option` or `.map(..)` of one type ([`Children`]).
    pub fn children(mut self, children: impl Children<'b>) -> Self { children.add_to(&mut self.children); self }
    /// Its id: `key` under the id scope it mounts in ([`id_scope`]), so a
    /// component's ids do not collide when it mounts twice.
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
    /// The id a component was given ([`Control`](crate::rx::components::Control)), on this element.
    pub fn named(mut self, id: Option<crate::name::NameId>) -> Self { if id.is_some() { self.id = id; } self }
    /// A kit part's id (`Part::Close`): named under the component that owns
    /// it, the nearest ancestor with an id (in a portal, the portal's
    /// owner), so `<dialog id> / Part::Close` finds a dialog's close button.
    pub fn part(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self.part = true; self }
    /// Runs `f` on `event`, with what the event carries
    /// (`.on(Click, |cx, e| ..)`, `.on(KeyDown, |cx, key| ..)`,
    /// `.on(EditAction::Duplicate, |cx, _| ..)`,
    /// `.on(listen::<RemoveRow>(), |cx, row| ..)`).
    pub fn on<E: super::On<'b>>(self, event: E, f: impl Fn(&mut Ui<'b>, &E::Payload) + 'b) -> Self { event.attach(self, f) }
    /// While focus is inside it, `shortcut` runs `action` (`keymap::Action`),
    /// ahead of the app's keymap (`keymap::bind`): keys of one panel, one
    /// plugin, one window's content. The nearest element's binding wins.
    pub fn shortcut(self, shortcut: crate::keymap::Shortcut, action: impl crate::keymap::Action) -> Self {
        let action = crate::name::intern(&action);
        self.bind(move |h, _| h.shortcuts.push((shortcut, action)))
    }
    /// The subtree is `keys`' context ([`KeymapFile::context`](crate::keymap::KeymapFile::context)):
    /// while focus is inside it, each of the context's bindings runs its
    /// action, as [`shortcut`](Self::shortcut) binds one.
    pub fn keymap(self, keys: &crate::keymap::ContextKeymap) -> Self {
        let bindings: Vec<_> = keys.bindings().to_vec();
        self.bind(move |h, _| h.shortcuts.extend(bindings))
    }
    /// A drag source: a press on it moved past a few pixels starts a drag
    /// carrying `f`'s data (it is in `State::Dragging` meanwhile), dropped
    /// where the pointer is released (`.on(Dropped, ..)`). By default the
    /// preview shows the source's visible text. Customize it with
    /// [`DragPreview::drag_preview`](super::drag::DragPreview::drag_preview).
    pub fn drag_data(mut self, f: impl Fn(&Ctx<'b>) -> crate::events::DragData + 'b) -> Self {
        self.overlay_part().drag.get_or_insert_with(Default::default).data.push(Box::new(f));
        self
    }
    pub(super) fn bind(mut self, bind: impl FnOnce(&mut crate::events::Handlers<'static>, &mut Ui<'b>) + 'b) -> Self {
        self.handlers.push(Box::new(move |handlers, cx, _| bind(handlers, cx)));
        self
    }
    /// Paint this element with `paint`, given its size; it repaints when a
    /// cell it reads changes (read [`time`] to animate).
    pub fn paint(mut self, paint: impl Fn(&Ctx<'b>, &mut crate::paint::Canvas, crate::paint::Bounds) + 'b) -> Self {
        self.drawing_part().canvas = Some(Box::new(move |cx, canvas, bounds| craft_planes::hot::call(|| paint(cx, canvas, bounds))));
        self
    }
    /// A style while `condition` holds: a state (`State::Hover`,
    /// `State::group(Card, State::Hover)`), a preference
    /// (`env::Pref(Density::Compact)`), a container's size
    /// (`Pane::Sidebar.width_below(240.0)`), a layout fact, these combined
    /// (`State::Hover & env::Pref(Pref::Dark)`), a `bool`, or
    /// `rule(|cx| ..)` over cells. Its hover, focus and pressed styles come
    /// after its other conditions, which they override.
    pub fn when(self, condition: impl crate::condition::When<'b>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        condition.apply(self, f(StyleRefinement::default()))
    }
    /// The style an app gave the component this element is the root of,
    /// over the component's own. An app background turns the backgrounds
    /// of the element's states into tints of it ([`tint_states`]).
    pub(crate) fn take_app_style(&mut self, style: &StyleRefinement) {
        if style.bg.is_some() { tint_states(&mut self.conditions); }
        self.style.refine(style);
    }
    /// Adds `style` under `condition`, refining the style it already has
    /// under the same condition.
    pub(crate) fn add_condition(mut self, condition: crate::condition::Condition, style: StyleRefinement) -> Self {
        match self.conditions.iter_mut().find(|(known, _)| *known == condition) {
            Some((_, known)) => known.refine(&style),
            None => self.conditions.push((condition, style)),
        }
        self
    }
    /// `value` as `key`'s value for this element and everything below it
    /// ([`View::provide`]); the builder goes on.
    pub fn provide<K: crate::env::EnvKey>(mut self, key: K, value: K::Value) -> Self {
        self.wraps.get_or_insert_with(Default::default).push(Box::new(move |view| view.provide(key, value)));
        self
    }
    /// `key`'s value following `rule` for this element and everything
    /// below it ([`View::provide_rule`]).
    pub fn provide_rule<K: crate::env::EnvKey>(mut self, key: K, rule: impl Fn(&Ctx<'b>) -> K::Value + 'b) -> Self
    where K::Value: PartialEq {
        self.wraps.get_or_insert_with(Default::default).push(Box::new(move |view| view.provide_rule(key, rule)));
        self
    }
    /// `key`'s value refined by `edit` for this element and everything below
    /// it ([`View::refine`]).
    pub fn refine<K: crate::env::EnvKey>(mut self, key: K, edit: impl crate::env::Refine<K>) -> Self {
        self.wraps.get_or_insert_with(Default::default).push(Box::new(move |view| view.refine(key, edit)));
        self
    }
    /// Names a group, whose states its descendants can style with.
    pub fn group(mut self, name: impl crate::name::Names<crate::name::kind::Group>) -> Self { self.names[0] = Some(crate::name::intern(&name)); self }
    /// Names a peer: later siblings style themselves by its states.
    pub fn peer(mut self, name: impl crate::name::Names<crate::name::kind::Peer>) -> Self { self.names[1] = Some(crate::name::intern(&name)); self }
    /// Names a container, for container conditions.
    pub fn container(mut self, name: impl crate::name::Names<crate::name::kind::Container>) -> Self { self.names[2] = Some(crate::name::intern(&name)); self }
    /// Its content scrolls vertically.
    pub fn scroll_y(mut self) -> Self { self.scrolling_part().scroll = Some((false, true)); self }
    /// [`scroll_y`](Self::scroll_y), by its CSS name.
    pub fn overflow_y_scroll(self) -> Self { self.scroll_y() }
    /// [`scroll_x`](Self::scroll_x), by its CSS name.
    pub fn overflow_x_scroll(self) -> Self { self.scroll_x() }
    /// [`scroll_both`](Self::scroll_both), by its CSS name.
    pub fn overflow_scroll(self) -> Self { self.scroll_both() }
    /// Its content scrolls horizontally.
    pub fn scroll_x(mut self) -> Self { self.scrolling_part().scroll = Some((true, false)); self }
    /// Its content scrolls on both axes.
    pub fn scroll_both(mut self) -> Self { self.scrolling_part().scroll = Some((true, true)); self }
    /// Its scroll offset as a cell: the frame writes it as the content
    /// scrolls, and writing it scrolls the content (clamped to what the
    /// content allows, the clamped offset written back). Scroll-to-item is
    /// a write of the item's offset.
    /// Tells `cell` how far its content can scroll on each axis (its
    /// content beyond its own size, as laid out): a scrollbar's extent.
    pub fn scroll_range<'a: 'b>(mut self, cell: Derived<'a, (f32, f32)>) -> Self { self.scrolling_part().scroll_range = Some(cell.within()); self }
    /// Its scroll offset as a cell: the frame writes it as the content scrolls,
    /// and writing it scrolls the content. Scrolls vertically unless told
    /// otherwise.
    pub fn scroll_offset(mut self, cell: impl super::components::IntoBinding<'b, (f32, f32)>) -> Self { self.scrolling_part().scroll_offset = Some(cell.into_binding()); if self.scrolling_part().scroll.is_none() { self.scrolling_part().scroll = Some((false, true)); } self }
    /// A modal: focus enters it, Tab stays inside, and focus goes back to
    /// what opened it when it goes.
    pub fn modal(mut self) -> Self { self.overlay_part().modal = Some(crate::graph::FocusScope::Modal); self }
    /// A focus scope that does not keep Tab inside (a menu): focus enters
    /// it when it opens and returns when it goes.
    pub fn focus_scope(mut self) -> Self { self.overlay_part().modal = Some(crate::graph::FocusScope::Enter); self }
    /// A scope that restores focus on removal. Its children can ask for
    /// initial focus with [`auto_focus`](Self::auto_focus).
    pub fn restoring_focus_scope(mut self) -> Self { self.overlay_part().modal = Some(crate::graph::FocusScope::Restore); self }
    /// Once focus enters, keep it within this scope without treating the rest of the page as a modal background.
    pub fn containing_focus_scope(mut self) -> Self { self.overlay_part().modal = Some(crate::graph::FocusScope::Contain); self }
    /// Prefer a control with this ID inside the opening scope. If absent,
    /// hidden or disabled the normal first Tab stop receives focus.
    pub fn initial_focus(mut self, target: impl crate::name::Names<crate::name::kind::Id>) -> Self {
        self.overlay_part().initial_focus = Some(crate::name::intern(&target));
        self
    }
    /// Where a focus scope returns focus on closing, if this node is still
    /// mounted and visible. Otherwise it uses its opener.
    pub fn restore_focus_to(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.overlay_part().restore_target = Some(target); self }
    /// Choose where this focus scope returns focus when it closes.
    pub fn restore_focus_with(mut self, choose: impl Fn(crate::focus::RestoreContext) -> crate::focus::Restore + 'static) -> Self {
        self.overlay_part().restore_callback = Some(alloc::rc::Rc::new(choose));
        self
    }
    /// A list that answers a field it belongs to (a combobox's): focus
    /// stays in the field when it opens, and a press inside it does not
    /// move focus, so typing goes on while the pointer chooses.
    pub fn keeps_focus_outside(mut self) -> Self { self.overlay_part().modal = Some(crate::graph::FocusScope::Stay); self }
    /// Writes its laid-out bounds to `cell` after each layout that moves it
    /// ([`Ui::bounds_cell`]).
    pub fn bounds<'a: 'b>(mut self, cell: Derived<'a, crate::paint::Bounds>) -> Self { self.bounds = Some(Box::new((cell.within(), false))); self }
    /// Its bounds in the content of the scroll container it is in, as a
    /// cell: where it is in what scrolls, which scrolling does not change
    /// (a list's anchoring rule reads it).
    pub fn bounds_in_content<'a: 'b>(mut self, cell: Derived<'a, crate::paint::Bounds>) -> Self { self.bounds = Some(Box::new((cell.within(), true))); self }
    /// Fills `slot` with this element while it is mounted ([`Ui::node_ref`]).
    /// Multiple observers share the same mounted element.
    pub fn node_ref<'a: 'b>(mut self, slot: Input<'a, Option<crate::view::ElementRef>>) -> Self {
        let slot = slot.within();
        if self.node_ref.is_none() {
            self.node_ref = Some(slot);
            return self;
        }
        self.handlers.push(Box::new(move |_, cx, target| {
            // A node_ref excludes this element from shared row templates.
            super::mount::mount_ref(cx, slot, target.expect("a mounted control"));
        }));
        self
    }
    /// Flash what updates in its subtree, as a devtools "highlight updates"
    /// mode does: each element under it that repaints, or that layout moves
    /// or resizes, is recorded where it shows (`debug::take_updates`), and
    /// a host draws them (the web canvas's overlay). It holds for every
    /// element under it, those mounted later included, down to one that
    /// says otherwise: on the app's root it covers the app, on a component
    /// only that component, and `flash_updates(false)` inside takes a part
    /// out. Elements under none follow `debug::set_flash_updates`.
    pub fn flash_updates(self, on: bool) -> Self { self.flash_updates_with(move |_| on) }
    /// `flash_updates`, following `f`: a settings toggle can turn it on and
    /// off.
    pub fn flash_updates_with(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.drawing_part().flash = Some(boxed_rule(f)); self }
    /// Whether Tab stops at it, following `f` (a group's one stop).
    pub fn tab_stop(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.tab_stop = Some(boxed_rule(f)); self }
    /// Its role for assistive technology (`Role::Button`, …).
    pub fn role(mut self, role: crate::a11y::Role) -> Self { self.semantics_part().role = Some(role); self }
    /// The address a link goes to, for assistive technology.
    pub fn href(mut self, href: &str) -> Self { self.semantics_part().href = Some(String::from(href)); self }
    /// A range's value, minimum and maximum (a progress bar, a slider),
    /// following `f`.
    pub fn aria_value(mut self, f: impl Fn(&Ctx<'b>) -> Option<[f32; 3]> + 'b) -> Self { self.semantics_part().value = Some(boxed_rule(f)); self }
    /// Its value as assistive technology reads it, following cells (a
    /// combobox's chosen item).
    pub fn aria_value_text<T: Into<super::Text>>(self, f: impl Fn(&Ctx<'b>) -> T + 'b) -> Self {
        let mut this = self;
        this.semantics_part().value_text = Some(built_text(f));
        this
    }
    /// Its accessible name, when its text does not say it.
    pub fn aria_label(mut self, label: impl Into<crate::rx::Text>) -> Self {
        self.semantics_part().label = Some(label.into());
        self
    }
    /// While invalid, it holds back the submit of the form it is in, which
    /// focuses it instead (a native form's validation).
    pub(crate) fn blocks_submit(mut self) -> Self { self.semantics_part().declared.blocks_submit = true; self }
    /// Its click submits the form it is in.
    pub(crate) fn submits(mut self) -> Self { self.semantics_part().declared.submits = true; self }
    /// What it clips comes into view a page at a time, by its own controls.
    pub(crate) fn pages(mut self) -> Self { self.semantics_part().declared.pages = true; self }
    /// With no name of its own, it is named by the words of the element it
    /// is anchored to (a popover by its trigger).
    pub fn named_by_anchor(mut self) -> Self { self.semantics_part().declared.named_by_anchor = true; self }
    /// Name this region by the control that points to it with aria_controls.
    pub fn named_by_controller(mut self) -> Self { self.semantics_part().declared.named_by_controller = true; self }
    /// Current page, step, date or other item, following a reactive rule.
    pub fn aria_current(mut self, kind: crate::a11y::CurrentKind, current: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.semantics_part().declared.current_kind = kind;
        self.state(crate::a11y::State::Current, current)
    }
    /// An anchored overlay dismissed (`.on(Dismiss, ..)`) when a scroll
    /// moves what it is anchored to; a scroll elsewhere, or inside it,
    /// leaves it open.
    pub fn closes_on_scroll(mut self) -> Self { self.semantics_part().declared.closes_on_scroll = true; self }
    /// Named first by the words of the element with id `key` (the nearest
    /// such), then by its own name (`aria-labelledby` naming another
    /// element and itself): a field in a section named by the section's
    /// heading and its own label.
    pub fn aria_labelled_by(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.semantics_part().declared.labelled_by = Some(crate::name::intern(&key)); self }
    /// Uses the accessible name of the mounted, exposed node in `target`.
    /// While that node is unavailable, the element keeps its own name.
    pub fn aria_labelled_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        let semantics = self.semantics_part();
        semantics.label_source = Some(Box::new(move |cx| [cx[target], None]));
        semantics.declared.label_source_keeps_own = false;
        self
    }
    /// Use this element's name followed by the name of the exposed node in 'target'.
    pub fn aria_labelled_by_ref_with_own(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        let semantics = self.semantics_part();
        semantics.label_source = Some(Box::new(move |cx| [cx[target], None]));
        semantics.declared.label_source_keeps_own = true;
        self
    }
    /// Takes its accessible name from two exposed elements in the given
    /// order. An unavailable source is skipped.
    pub fn aria_labelled_by_refs(
        mut self,
        first: Input<'b, Option<crate::view::ElementRef>>,
        second: Input<'b, Option<crate::view::ElementRef>>,
    ) -> Self {
        let semantics = self.semantics_part();
        semantics.label_source = Some(Box::new(move |cx| [cx[first], cx[second]]));
        semantics.declared.label_source_keeps_own = false;
        self
    }
    /// Takes its description from an exposed element (`aria-describedby`).
    /// The element's own description is used while the source is unavailable.
    pub fn aria_described_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.semantics_part().description_source = Some(Box::new(move |cx| [cx[target], None]));
        self
    }
    /// Include a second exposed source after the first accessible description.
    pub fn aria_also_described_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        let semantics = self.semantics_part();
        let previous = semantics.description_source.take();
        semantics.description_source = Some(Box::new(move |cx| {
            let first = previous.as_ref().and_then(|source| source(cx)[0]);
            [first, cx[target]]
        }));
        self
    }
    /// Links to an exposed element with structured supplemental information
    /// (`aria-details`). Its content stays separate from the accessible description.
    pub fn aria_details_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.semantics_part().details_source = Some(Box::new(move |cx| cx[target]));
        self
    }
    /// Its accessible name following cells: an element whose content
    /// stands for something that changes (a calendar's day as the month
    /// turns).
    pub fn aria_label_with<T: Into<super::Text>>(self, f: impl Fn(&Ctx<'b>) -> T + 'b) -> Self {
        let mut this = self;
        this.semantics_part().label_rule = Some(built_text(f));
        this
    }
    /// A description assistive technology reads after the name: a field's
    /// hint or format (`aria-description`).
    pub fn aria_description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.semantics_part().description = Some(text.into()); self }
    /// Its description following cells (empty: none): a hint that comes
    /// and goes, a long press's that holds only while it is enabled.
    pub fn aria_description_with<T: Into<super::Text>>(mut self, f: impl Fn(&Ctx<'b>) -> T + 'b) -> Self {
        self.semantics_part().description_rule = Some(built_text(f));
        self
    }
    /// What kind of thing it is, in words, where its role does not say
    /// enough (`aria-roledescription`): a drop indicator's "drop indicator".
    pub fn aria_role_description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.semantics_part().role_description = Some(text.into()); self }
    /// Busy while `f` holds (`aria-busy`): its content is loading, as a
    /// list waiting for its next page.
    pub fn aria_busy(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.state(crate::a11y::State::Busy, f) }
    /// Tells assistive technology that this collection allows more than one selection.
    pub fn aria_multiselectable(mut self) -> Self {
        self.semantics_part().declared.multiselectable = true;
        self
    }
    pub(crate) fn isolate_overlay_accessibility(mut self, scope: crate::a11y::OverlayAccessibility) -> Self {
        self.semantics_part().declared.isolate_overlay = Some(scope);
        self
    }

    pub(crate) fn aria_only_with_touch(mut self) -> Self {
        self.semantics_part().declared.touch_only = true;
        self
    }

    /// Keep this portal's root readable by assistive technology while a modal is open.
    /// For notifications, which can appear after the modal opens.
    pub fn aria_top_layer(mut self) -> Self {
        self.semantics_part().declared.top_layer = true;
        self
    }
    /// Which way it runs, for assistive technology (`aria-orientation`): a
    /// slider's track, a separator, a tab list, a toolbar.
    pub fn aria_orientation(mut self, orientation: crate::a11y::Orientation) -> Self { self.semantics_part().declared.orientation = Some(orientation); self }
    /// The kind of popup it opens (`aria-haspopup`): a menu button's
    /// menu, a select's listbox.
    pub fn aria_haspopup(mut self, popup: crate::a11y::Popup) -> Self { self.semantics_part().declared.has_popup = Some(popup); self }
    /// The node this control operates (`aria-controls`). A node ref is
    /// filled when its target mounts and cleared when it goes away.
    /// Hidden or unmounted targets are never advertised.
    pub fn aria_controls(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.semantics_part().controls = Some(Box::new(move |cx| cx[target]));
        self
    }
    /// How this editable combobox completes its text.
    pub fn aria_autocomplete(mut self, autocomplete: crate::a11y::Autocomplete) -> Self {
        self.semantics_part().declared.autocomplete = Some(autocomplete);
        self
    }
    /// Its popup (`aria_haspopup`) and expanded state belong to the first
    /// control inside it: a wrapper around a trigger the app built (a
    /// dropdown menu's button), as React Aria's `MenuTrigger` hands them
    /// to its button.
    pub fn lend_to_control(mut self) -> Self { self.semantics_part().declared.lends = true; self }
    /// Its level in a hierarchy (`aria-level`), counted from 1: a tree
    /// item's depth, a nested list's. A heading's level is its role's
    /// (`Role::Heading(2)`); this overrides it.
    pub fn aria_level(mut self, level: usize) -> Self { self.semantics_part().declared.level = Some(level); self }
    /// How far one step moves its value (`aria_value`): what an arrow key
    /// does to a slider.
    pub fn aria_value_step(mut self, step: f32) -> Self { self.semantics_part().declared.value_step = Some(step); self }
    /// Its place in its set and the set's size, counted from 1
    /// (`aria-posinset`, `aria-setsize`). The tree counts them from its
    /// siblings of the same role for options, menu items, tabs, list items,
    /// rows and radios (`Role::in_a_set`); declare them when the siblings
    /// drawn are not the whole set (a virtualized list's window of rows).
    pub fn aria_set_position(mut self, position: usize, size: usize) -> Self { self.semantics_part().declared.set_position = Some((position, size)); self }
    /// Its place in its set and the set's size ([`aria_set_position`](Self::aria_set_position)),
    /// following cells: an option of a list whose items come and go, or
    /// a windowed list's row that a scroll gives another key. `None`
    /// leaves the tree to count them from its siblings.
    pub fn aria_set_position_with(mut self, f: impl Fn(&Ctx<'b>) -> Option<(usize, usize)> + 'b) -> Self { self.semantics_part().set_position_rule = Some(boxed_rule(f)); self }
    /// Where it stands in a tree or a grid ([`Structure`](crate::a11y::Structure)),
    /// declared once: a column header's place.
    pub fn aria_structure(mut self, structure: crate::a11y::Structure) -> Self { self.semantics_part().declared.structure = structure; self }
    /// Where it stands in a tree or a grid, following cells: a tree item's
    /// level, a windowed table row's place among all the rows
    /// (`aria-rowindex`) and their count, a cell's column, how a column
    /// header sorts (`aria-sort`).
    pub fn aria_structure_with(mut self, f: impl Fn(&Ctx<'b>) -> crate::a11y::Structure + 'b) -> Self { self.semantics_part().structure_rule = Some(boxed_rule(f)); self }
    /// A control a keyboard operates (`Role::operated_by_keyboard`) that
    /// does not take focus, because `why`: a combobox whose text field takes
    /// it. The audit asks every such control to take focus or say why not
    /// (`audit::Rule::KeyboardFocus`); the reason is what makes it a
    /// decision rather than an omission.
    pub fn not_focusable(mut self, why: &'static str) -> Self { self.semantics_part().declared.focus_declined = Some(why); self }
    /// Its composite's active descendant while `f` holds
    /// (`aria-activedescendant`, `State::ActiveDescendant`): the highlighted
    /// option of a combobox whose focus stays in its field. The node that
    /// holds focus points at it (`A11yNode::active_descendant`).
    pub fn aria_active_descendant(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.state(crate::a11y::State::ActiveDescendant, f) }
    /// A text field that takes several lines (`aria-multiline`,
    /// `State::Multiline`).
    pub fn aria_multiline(self) -> Self { self.state(crate::a11y::State::Multiline, |_| true) }
    /// A live region (`aria-live="polite"`, role `status` unless it has
    /// one): when text in it changes, assistive technology reads it out, so
    /// a result count or the selected result is heard without looking.
    /// Arrow keys (and a gamepad's directions, which hosts send as arrows)
    /// move focus inside it to the nearest focusable element that way, by
    /// where things are drawn rather than their order: a settings screen
    /// on a TV or a console. Arrows a control uses (a field's caret, a
    /// slider) stay its own.
    pub fn arrow_navigation(mut self) -> Self { self.arrows = true; self }
    /// An icon (`icon`) filled in its color rather than outlined: a chosen
    /// star, a solid heart. Does nothing on an element without an icon.
    pub fn filled(mut self) -> Self {
        if let Some(icon) = self.drawing.as_mut().and_then(|d| d.icon.as_mut()) { icon.3 = true; }
        self
    }
    /// Shows `image` (`crate::image`) stretched over its content box. Its
    /// size is the image's until set otherwise. An update to the image
    /// repaints this element alone.
    pub fn image(mut self, image: crate::image::ImageId) -> Self {
        if let Some((w, h)) = crate::image::size(image) {
            if self.style.width.is_none() { self = self.w(crate::style::px(w as f32)); }
            if self.style.height.is_none() { self = self.h(crate::style::px(h as f32)); }
        }
        self.drawing_part().image = Some(image);
        if self.semantics_part().role.is_none() { self.semantics_part().role = Some(crate::a11y::Role::Image); }
        self
    }
    /// A live region: assistive technology announces its changes (the status
    /// role unless it has one).
    pub fn live(mut self) -> Self {
        self.semantics_part().live = true;
        if self.semantics_part().role.is_none() { self.semantics_part().role = Some(crate::a11y::Role::Status); }
        self
    }
    /// A live region that announces a change immediately.
    pub fn live_assertive(self) -> Self {
        let mut element = self.live();
        element.semantics_part().declared.live_assertive = true;
        element
    }
    /// A state (`Disabled`, `Selected`, `Checked`…) that follows `f`: what
    /// assistive technology reads, and state styles match.
    /// In state `key` while `f` holds: a kit state (`State::Checked`, which
    /// assistive technology also hears) or the app's own (`impl Names<kind::State>`),
    /// for `.when(state, ..)` conditions here and in groups and peers.
    pub fn state(mut self, key: impl crate::name::Names<crate::name::kind::State> + 'static, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        let rule = boxed_rule(f);
        match (&key as &dyn core::any::Any).downcast_ref::<crate::a11y::State>() {
            Some(state) => self.flags.push((*state, rule)),
            None => self.app_states.push((crate::condition::state_bit(&key), rule)),
        }
        self
    }
    /// Ease `props` when they change, over `motion`'s duration (a motion
    /// token, retuned by the theme and reduced motion), as CSS `transition`
    /// does: `.transition(Props::OPACITY | Props::TRANSFORM, Motion::Normal)`.
    pub fn transition(mut self, props: crate::motion::Props, motion: crate::motion::Motion) -> Self { self.transition = Some((props, motion)); self }
    /// Inert while `f` holds: it and what is in it take no pointer, focus
    /// or reading (an overlay on its way out).
    pub fn inert(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.overlay_part().inert = Some(boxed_rule(f)); self }
    /// Checked while `f` holds.
    pub fn checked(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.state(crate::a11y::State::Checked, f) }
    /// Neither checked nor unchecked while `f` holds (some of a group):
    /// assistive technology reads it as mixed (`State::Indeterminate`).
    pub fn indeterminate(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.state(crate::a11y::State::Indeterminate, f) }
    /// Selected while `f` holds (the chosen tab, option or row).
    pub fn selected(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.state(crate::a11y::State::Selected, f) }
    /// Expanded while `f` holds (a disclosure's trigger).
    pub fn expanded(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.state(crate::a11y::State::Expanded, f) }
    /// Disabled while `f` holds.
    pub fn disabled(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.state(crate::a11y::State::Disabled, f) }
    /// A recipe's look: its base style, and its hover, pressed and focus
    /// styles as this element's.
    pub fn look(mut self, look: &crate::recipe::Look) -> Self {
        self.style.refine(&look.base);
        // For the inspector: the recipe's part, and the style as the
        // recipe left it (what is set later is the element's own).
        if crate::condition::recording_layers() {
            self.recipe = Some(Box::new((look.source, look.base.clone(), self.style.clone())));
        }
        // Only the states the recipe styles: each one costs its element a
        // cell and handlers.
        let some = |r: &StyleRefinement| (!r.set_fields().is_empty()).then(|| r.clone());
        self.set_state_style(HOVER, some(&look.hover));
        self.set_state_style(FOCUS, some(&look.focus));
        self.set_state_style(ACTIVE, some(&look.active));
        self
    }

    /// Set (or, with `None`, clear) the hover, focus or pressed style: a
    /// condition on the graph's state bit, one per slot (setting it again
    /// replaces it). Hover and pressed hold only while enabled: a disabled
    /// control gives no pointer feedback.
    fn set_state_style(&mut self, slot: usize, style: Option<StyleRefinement>) {
        let condition = state_condition(slot);
        self.conditions.retain(|(c, _)| *c != condition);
        if let Some(style) = style { self.conditions.push((condition, style)); }
    }
    /// Takes keyboard focus (Tab stops at it).
    pub fn focusable(mut self) -> Self { self.focusable = true; self }
    /// A press on it ends without a click when the pointer leaves it, as
    /// React Aria's `shouldCancelOnPointerExit`: coming back does not
    /// press it again. Without it, a press shows as pressed only while the
    /// pointer is over it, and clicks if released there.
    pub fn cancel_press_on_exit(self) -> Self { self.bind(|h, _| h.cancel_on_exit = true) }
    /// A move handler on this element still allows touch panning until
    /// the interaction claims the gesture with `events::keep_touch`.
    pub(crate) fn allows_touch_pan(self) -> Self { self.bind(|h, _| h.pans = true) }

    pub(crate) fn touch_drag_axis(self, axis: crate::a11y::Orientation) -> Self {
        self.allows_touch_pan().bind(move |h, _| h.touch_drag_axis = Some(axis))
    }
    /// Focus on a touch tap or a claimed long press, after panning has had
    /// a chance to take the gesture.
    pub(crate) fn touch_focus(self) -> Self { self.bind(|h, _| h.touch_focus = true) }
    /// A pointer press on it leaves focus where it is (React Aria's
    /// `preventFocusOnPress`): a toolbar's button that acts on the field
    /// being edited. The keyboard still focuses it.
    pub fn keeps_focus_on_press(self) -> Self { self.bind(|h, _| h.keeps_focus = true) }
    /// The group a focus manager moves in ([`crate::focus::next`] and the
    /// rest, from inside it): React Aria's `FocusScope` with its
    /// `useFocusManager`. It changes nothing else about focus.
    pub fn focus_group(self) -> Self { self.bind(|h, _| h.focus_group = true) }
    /// It takes focus as it mounts, with a ring (React Aria's
    /// `autoFocus`): the field a page opens on.
    pub fn auto_focus(self) -> Self { self.bind(|h, _| h.auto_focus = true) }
    /// Runs `f` when a press on it (the mouse's main button or a finger)
    /// is held `threshold_ms` without leaving it or being let go: a long
    /// press. The press then clicks nothing. A keyboard never makes one.
    pub fn on_long_press(self, threshold_ms: f64, f: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.on_long_press_when(threshold_ms, |_, _| true, f)
    }
    pub(crate) fn on_long_press_when(
        self,
        threshold_ms: f64,
        accepts: impl Fn(&Ctx<'b>, bool) -> bool + 'b,
        f: impl Fn(&mut Ui<'b>) + 'b,
    ) -> Self {
        let accepts = alloc::rc::Rc::new(accepts);
        let f = alloc::rc::Rc::new(f);
        let held = alloc::rc::Rc::new(core::cell::Cell::new(None::<u64>));
        let (on_leave, on_up) = (held.clone(), held.clone());
        self.on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
            let touch = event.touch;
            if !accepts(cx, touch) { return; }
            let press = crate::events::current_press();
            held.set(press);
            let (held, accepts, f) = (held.clone(), accepts.clone(), f.clone());
            cx.task(crate::tasks::sleep(threshold_ms), move |cx, ()| {
                if press.is_none() || held.get() != press || crate::events::current_press() != press { return; }
                held.set(None);
                if !accepts(cx, touch) { return; }
                crate::events::press_dragged();
                if touch { crate::platform::long_press_feedback(); }
                f(cx);
            });
        })
        .on(crate::rx::Hover, move |_, &over| if !over { on_leave.set(None) })
        .on(crate::rx::MouseUp(crate::events::MouseButton::Left), move |_, _| on_up.set(None))
    }
    /// Style that follows cells: `f` gets the style so far and returns it
    /// changed, and re-runs when what it reads changes.
    pub fn style_with(mut self, f: impl Fn(&Ctx<'b>, StyleRefinement) -> StyleRefinement + 'b) -> Self {
        self.reactive.push(Box::new(move |cx, style| craft_planes::hot::call(|| f(cx, style))));
        self
    }
    /// Its look made again by `make` where its style is computed, once the
    /// control metrics of the theme that applies to it
    /// ([`Theme::controls`](crate::theme::Theme)) are not those it was
    /// built with (`Theme::with_controls` after a switch): the look under
    /// them, then `over` (the app's own style) on top. Before any other
    /// reactive style, so states' styles still win. Free until the metrics
    /// change.
    pub(crate) fn live_look(self, make: impl Fn() -> crate::recipe::Look + 'b, over: &StyleRefinement) -> Self {
        let own = crate::rx::context::subtree_theme();
        let theme_now = move || own.as_ref().map_or_else(crate::theme::current_theme, |t| t.now());
        let built = theme_now().controls.clone();
        let over = over.clone();
        // The metrics last made under, and the look then (`None`: as built).
        let made: core::cell::RefCell<(crate::theme::ControlScale, Option<StyleRefinement>)> = core::cell::RefCell::new((built, None));
        self.style_with(move |cx, s| {
            // Its own rule when the element has several reactive styles:
            // it follows the window's theme itself.
            super::env::track(cx, super::env::Env::Theme);
            let theme = theme_now();
            let mut made = made.borrow_mut();
            if made.0 != theme.controls {
                let look = crate::theme::with_theme(theme.clone(), &make).base;
                *made = (theme.controls.clone(), Some(look));
            }
            match &made.1 {
                Some(look) => { let mut s = s; s.refine(look); s.refine(&over); s }
                None => s,
            }
        })
    }
}

impl<'b> From<Element<'b>> for View<'b> {
    fn from(mut element: Element<'b>) -> Self {
        let wraps = element.wraps.take().map(|wraps| *wraps).unwrap_or_default();
        wraps.into_iter().fold(View(Inner::Element(Box::new(element))), |view, wrap| wrap(view))
    }
}

/// Words as a child: `.child(Text::data(name))`; a `#[messages]` value works directly as `.child(M::Save)`.
impl From<super::Text> for View<'_> {
    fn from(text: super::Text) -> Self { text.element().into() }
}
