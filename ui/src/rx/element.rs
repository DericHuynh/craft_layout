//! Views and elements: `View`, `IntoView`, the `Element` builder and the
//! functions that make elements (`div`, `text`, `label`, `msg`, ...).

#[allow(unused_imports)]
use super::*;

// ---------------------------------------------------------------------------
// Views

pub type TextFn<'b> = Box<dyn Fn(&Ctx) -> String + 'b>;

/// What a component returns.
pub struct View<'b>(pub(crate) Inner<'b>);

/// Something that can be a child: an element, a component, text, or a
/// type of the app's own that implements it. It exists for its error: a child of
/// the wrong type is named, with what would do instead, rather than an
/// `Into` bound deep in a builder chain (sheet row 81).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a view, so it cannot be a child",
    label = "this child's type is `{Self}`",
    note = "a child is an element (`column()`, `label(..)`, `text(|cx| ..)`), a component (`Button::new(..)`), or text: `label(M::Save)` for a message, `Text::data(..)` for the user's words, or `Text::fixed(\"..\")` for English not yet a message",
    note = "to show your own type, write `impl IntoView<'_> for {Self}`, or build it into an element where it is used"
)]
pub trait IntoView<'b> {
    fn into_view(self) -> View<'b>;
}



pub(crate) enum Inner<'b> {
    Empty,
    Element(Box<Element<'b>>),
    /// A keyed region: mounts itself under its anchor.
    Keyed(Box<dyn FnOnce(&mut Ui<'b>, El, El) + 'b>),
    /// A component, called in the scope it mounts in.
    Component(Box<dyn FnOnce(&mut Ui<'b>) -> View<'b> + 'b>),
    /// A view mounted in the overlay layer, above the window's content.
    Portal(Box<View<'b>>),
    /// A view whose ids are under `Id`.
    IdScope(crate::name::NameId, Box<View<'b>>),
    /// A view with these contexts ([`with_design`]).
    Contexts(Contexts, Box<View<'b>>),
    /// A view with a value provided ([`provide`]).
    Provided(core::any::TypeId, Rc<dyn core::any::Any>, Box<View<'b>>),
    /// Views side by side where this one stands, with no element of their
    /// own: what a boundary with two branches returns.
    Many(Vec<View<'b>>),
}

impl<'b> View<'b> {
    pub fn empty() -> Self { View(Inner::Empty) }
    /// Hidden while `shown` does not hold, kept mounted (its state kept):
    /// an element hides itself; other views get a box to hide.
    pub(crate) fn hidden_unless(self, shown: impl Fn(&Ctx) -> bool + 'b) -> View<'b> {
        match self.0 {
            Inner::Element(element) => element.style_with(move |cx, s| if shown(cx) { s } else { s.hidden() }).into(),
            other => div().style_with(move |cx, s| if shown(cx) { s } else { s.hidden() }).child(View(other)).into(),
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
///    (`.bg(..)`, `.refine_style(..)`), in the order written;
/// 2. its reactive styles (`.style_with(..)`), in the order written;
/// 3. its conditions while they hold (`.when_state(..)`, `.when_pref(..)`,
///    `.group_hover(..)`, container conditions), in the order written;
/// 4. its hover, focus and pressed styles (`.hover(..)`, `.focus(..)`,
///    `.active(..)`), in that order wherever they are written: pressed
///    over focus over hover, all over the rest.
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
    pub(crate) text: Option<TextFn<'b>>,
    /// Properties eased when they change, and over what.
    pub(crate) transition: Option<(crate::motion::Props, crate::motion::Motion)>,
    /// The app's own states (`Names<kind::State>`) by bit, and when each is on.
    pub(crate) app_states: Vec<(u32, Box<dyn Fn(&Ctx) -> bool + 'b>)>,
    /// How it arranges its children (`grid()`: a grid), for a switch.
    pub(crate) arrangement: crate::view::arrange::Kind,
    /// Whether its id is a kit part's: under the nearest ancestor with an
    /// id (or, in a portal, the portal's owner), not under the id scope.
    pub(crate) part: bool,
    /// The message its text came from ([`msg`]): it is found by the key.
    pub(crate) message: Option<crate::name::NameId>,
    /// Where its words came from (`Text`), for the identity check.
    pub(crate) origin: Option<super::words::TextOrigin>,
    /// Styles under conditions on the graph's state (a group's hover, a
    /// peer's check, a layout fact, a container's size), in order.
    pub(crate) conditions: Vec<(crate::condition::Condition, StyleRefinement)>,
    /// Its group, peer and container names, for others' conditions.
    pub(crate) names: [Option<crate::name::NameId>; 3],
    pub(crate) style: StyleRefinement,
    /// Style that follows cells: applied over `style` whenever it changes.
    pub(crate) reactive: Vec<Box<dyn Fn(&Ctx, StyleRefinement) -> StyleRefinement + 'b>>,
    /// Its id's last segment, under the id scope it mounts in ([`id_scope`]).
    pub(crate) id: Option<crate::name::NameId>,
    /// Each handler, bound to the element's scope when it mounts.
    pub(crate) handlers: Vec<Bind<'b>>,
    pub(crate) focusable: bool,
    pub(crate) tab_stop: Option<Box<dyn Fn(&Ctx) -> bool + 'b>>,
    /// The cell its laid-out bounds go to.
    pub(crate) bounds: Option<(&'b Input<'static, crate::paint::Bounds>, bool)>,
    /// The slot that holds it while it is mounted.
    pub(crate) node_ref: Option<&'b Input<'static, Option<crate::view::ElementRef>>>,
    /// The recipe's look it was given, and its style right after (only
    /// while the inspector records layers).
    pub(crate) recipe: Option<Box<(Option<crate::recipe::LookSource>, StyleRefinement, StyleRefinement)>>,
    /// Arrow keys move focus spatially inside it (`arrow_navigation`).
    pub(crate) arrows: bool,
    /// States assistive technology and styles read (disabled, selected…),
    /// each following cells.
    pub(crate) flags: Vec<(crate::a11y::State, Box<dyn Fn(&Ctx) -> bool + 'b>)>,
    /// What assistive technology reads: role, name, description, link, value, live region.
    pub(crate) semantics: Option<Box<Semantics<'b>>>,
    /// Being an overlay or a focus scope: where it is placed, what dismisses it, when it is inert.
    pub(crate) overlay: Option<Box<Overlay<'b>>>,
    /// Scrolling: on which axes, and the cell holding its offset.
    pub(crate) scrolling: Option<Box<Scrolling<'b>>>,
    /// What it draws besides its box: an icon, an image, a canvas painter, styled text runs.
    pub(crate) drawing: Option<Box<Drawing<'b>>>,
    pub(crate) children: Vec<View<'b>>,
}

/// What assistive technology reads: role, name, description, link, value, live region. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Semantics<'b> {
    /// Its role, name and link address for assistive technology.
    pub(crate) role: Option<crate::a11y::Role>,
    pub(crate) label: Option<String>,
    /// The message its `aria_label` came from.
    pub(crate) label_message: Option<crate::name::NameId>,
    /// What assistive technology reads after the name (`aria-description`).
    pub(crate) description: Option<String>,
    /// A live region (`live`).
    pub(crate) live: bool,
    pub(crate) href: Option<String>,
    /// A range's value, minimum and maximum, following cells.
    pub(crate) value: Option<Box<dyn Fn(&Ctx) -> Option<[f32; 3]> + 'b>>,
    /// Its value as text, for assistive technology.
    pub(crate) value_text: Option<Box<dyn Fn(&Ctx) -> String + 'b>>,
}

/// Being an overlay or a focus scope: where it is placed, what dismisses it, when it is inert. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Overlay<'b> {
    /// Where it is placed in the overlay layer: next to an element, or in
    /// the window's center.
    pub(crate) anchor: Option<(Option<&'b Input<'static, Option<crate::view::ElementRef>>>, crate::graph::Placement, f32)>,
    /// A point the overlay is placed at instead of an element.
    pub(crate) anchor_point: Option<&'b Input<'static, (f32, f32)>>,
    /// Whether it is a focus scope: focus enters it when it opens and
    /// returns when it goes; `true` keeps Tab inside (a modal).
    pub(crate) modal: Option<bool>,
    /// What an outside press or Escape does (an overlay's).
    pub(crate) dismiss: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    /// While it holds: no pointer, focus or reading (a dialog leaving).
    pub(crate) inert: Option<Box<dyn Fn(&Ctx) -> bool + 'b>>,
}

/// Scrolling: on which axes, and the cell holding its offset. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Scrolling<'b> {
    /// Whether it scrolls, on each axis, and the cell holding its offset.
    pub(crate) scroll: Option<(bool, bool)>,
    pub(crate) scroll_offset: Option<&'b Input<'static, (f32, f32)>>,
}

/// What it draws besides its box: an icon, an image, a canvas painter, styled text runs. An element has this part only when one of its builders set
/// it.
#[derive(Default)]
pub(crate) struct Drawing<'b> {
    /// An icon's path, its right-to-left path, stroke width, and fill.
    pub(crate) icon: Option<(&'static str, Option<&'static str>, f32, bool)>,
    /// The image it shows (`image`).
    pub(crate) image: Option<crate::image::ImageId>,
    /// Paints the element from cells it reads (its size, the clock).
    pub(crate) canvas: Option<Box<dyn Fn(&Ctx, &mut crate::paint::Canvas, crate::paint::Bounds) + 'b>>,
    /// A rich text's styled runs ([`text_spans`]).
    pub(crate) spans: Option<Vec<crate::view::SpanRange>>,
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
    use crate::condition::{Condition, Kind};
    match slot {
        HOVER => Condition(Kind::OwnEnabled(crate::graph::HOVER)),
        FOCUS => Condition(Kind::Own(crate::graph::FOCUS)),
        _ => Condition(Kind::OwnEnabled(crate::graph::ACTIVE)),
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
pub(super) type Bind<'b> = Box<dyn FnOnce(&mut crate::events::Handlers<'static>, &mut Ui<'b>) + 'b>;

/// Runs a handler in its scope, in a transaction on the root (an event,
/// from the graph). Nothing if the scope has gone.
/// Server state a component owns ([`Ui::resource`]).
pub struct Resource<'b, T: 'static> {
    /// The last value fetched; `None` before the first lands.
    pub value: &'b Input<'static, Option<T>>,
    /// Whether a fetch is in flight.
    pub pending: &'b Input<'static, bool>,
    pub(crate) reloads: &'b Input<'static, u64>,
    /// The action a reload made inside one keeps open until the fetch lands.
    pub(crate) joined: &'b core::cell::Cell<Option<craft_reactive::Joined>>,
}

impl<T: 'static> Resource<'_, T> {
    /// Fetches again with the same key. Inside an action ([`Ui::action`])
    /// the action waits for the answer: its optimistic writes stay until
    /// the new value shows.
    pub fn reload(&self, cx: &mut Ctx) {
        if let Some(joined) = cx.join_action() && let Some(older) = self.joined.replace(Some(joined)) { cx.leave_action(older); }
        cx[self.reloads] += 1;
    }
    /// The value, once a fetch has landed and none is in flight (tracked):
    /// `None` while loading. With a `Result` value, `Some(Err(..))` is the
    /// failed state.
    pub fn loaded<'a>(&self, cx: &'a Ctx) -> Option<&'a T> {
        if cx[self.pending] { None } else { cx[self.value].as_ref() }
    }
    /// Whether a fetch is in flight (tracked).
    pub fn loading(&self, cx: &Ctx) -> bool { cx[self.pending] }
}

/// Runs the engine handler `id` with `event` (a stale one does nothing).
/// [`call`], for the crate's modules outside the view layer.
pub(crate) fn call_handler<E: Clone + 'static>(id: craft_reactive::HandlerId<E>, event: &E) { call(id, event) }

pub(super) fn call<E: Clone + 'static>(id: craft_reactive::HandlerId<E>, event: &E) {
    // Called while the root runs (from inside a handler or an effect): run
    // it once the root is done, not never.
    if BUSY.with(|b| b.get()) {
        let event = event.clone();
        QUEUED.with(|q| q.borrow_mut().push(Box::new(move |cx: &mut Ctx| { cx.call(id, &event); })));
        return;
    }
    with_root(|cx| cx.call(id, event));
}

impl Styled for Element<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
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
    use crate::style::SequenceStyle;
    div().flex_row()
}

/// A box.
#[track_caller]
pub fn div<'b>() -> Element<'b> {
    Element { kind: NodeKind::Box, made_at: core::panic::Location::caller(), text: None, transition: None, arrangement: crate::view::arrange::Kind::Sequence, app_states: Vec::new(), part: false, message: None, origin: None, conditions: Vec::new(), names: [None; 3], style: StyleRefinement::default(), reactive: Vec::new(), id: None, handlers: Vec::new(), focusable: false, tab_stop: None, bounds: None, node_ref: None, recipe: None, arrows: false, flags: Vec::new(), semantics: None, overlay: None, scrolling: None, drawing: None, children: Vec::new() }
}

/// An icon from the kit's set or the app's (`IconKey`): 16 px, in the text
/// color.
/// An icon box drawing `path` (mirrored right to left as `mirrored`).
pub(crate) fn glyph<'b>(path: &'static str, mirrored: Option<&'static str>) -> Element<'b> {
    let mut element = div().size_4();
    element.drawing_part().icon = Some((path, mirrored, 2.0, false));
    element
}

#[track_caller]
pub fn icon<'b>(key: impl crate::components::IconKey) -> Element<'b> {
    let mut element = div().size_4();
    element.drawing_part().icon = Some((key.path(), key.mirrored(), 2.0, false));
    element
}

/// A box of text that follows `f`.
#[track_caller]
pub fn text<'b>(f: impl Fn(&Ctx) -> String + 'b) -> Element<'b> {
    let mut element = div();
    element.kind = NodeKind::Text;
    element.text = Some(Box::new(f));
    element
}

/// A message's text (see [`crate::strings`]), recorded with its key:
/// `msg(TasksMsg::NewTask)`. As in the old API, the text is the locale's
/// when it is built.
pub fn msg<'b>(message: impl crate::name::Message) -> Element<'b> {
    let (key, shown) = message_parts(&message);
    let mut element = text(move |_| shown.clone());
    element.message = Some(key);
    element
}

/// A message's key and its text as the graph takes it.
pub(crate) fn message_parts(message: &impl crate::name::Message) -> (crate::name::NameId, String) {
    let (text, isolates) = crate::strings::strip_isolates(&crate::strings::marked_text(message));
    // The graph takes isolated values marked, and strips the marks.
    let text = if isolates.is_empty() { text } else { crate::strings::mark_isolates(&text, &isolates) };
    (crate::name::intern(message), text)
}


/// One of a message's other texts ([`MessagePart`](crate::strings::MessagePart):
/// its tooltip, its access key), recorded with the message's key; `None`
/// when the message has none.
pub fn msg_part<'b>(message: impl crate::name::Message, part: crate::strings::MessagePart) -> Option<Element<'b>> {
    let (text, isolates) = crate::strings::strip_isolates(&crate::strings::marked_part(&message, part)?);
    let shown = if isolates.is_empty() { text } else { crate::strings::mark_isolates(&text, &isolates) };
    let mut element = plain(&shown);
    element.message = Some(crate::name::intern(&message));
    Some(element)
}

/// A message whose arguments are styled: `styles` pairs an argument's
/// index (in the message's declaration) with a span giving its style
/// (`span("").text_color(..)`; its text is not used). A translation may
/// move an argument anywhere in its sentence, and its style moves with it:
/// each argument is found where the translation inserted it (its isolated
/// range), not where the English has it.
pub fn msg_styled<'b, 'a>(message: impl crate::name::Message, styles: impl IntoIterator<Item = (usize, crate::view::Span<'a>)>) -> Element<'b> {
    let (text, isolates) = crate::strings::strip_isolates(&crate::strings::marked_text(&message));
    let args: Vec<String> = message.arg_texts().iter().map(|a| crate::strings::strip_isolates(a).0).collect();
    let mut used = alloc::vec![false; isolates.len()];
    let mut ranges = Vec::new();
    for (index, style) in styles {
        let Some(value) = args.get(index) else { continue };
        let found = isolates.iter().enumerate().find(|(i, (start, end))| !used[*i] && text.get(*start as usize..*end as usize) == Some(value.as_str()));
        if let Some((i, &(start, end))) = found {
            used[i] = true;
            if let Some(range) = style.range(start, end) { ranges.push(range); }
        }
    }
    ranges.sort_by_key(|r| r.start);
    let shown = if isolates.is_empty() { text } else { crate::strings::mark_isolates(&text, &isolates) };
    let mut element = plain(&shown);
    element.message = Some(crate::name::intern(&message));
    if !ranges.is_empty() { element.drawing_part().spans = Some(ranges); }
    element
}

/// A message's text as a string, for builders that take one.
pub fn msg_text(message: impl crate::name::Message) -> String { crate::strings::text(&message) }

/// Text in runs, each in the element's style until it says otherwise:
/// `text_spans([span("Build "), span("failed").font_bold()])`.
pub fn text_spans<'b, 'a>(spans: impl IntoIterator<Item = crate::view::Span<'a>>) -> Element<'b> {
    let (joined, ranges) = crate::view::join_spans(spans);
    let mut element = plain(&joined);
    element.drawing_part().spans = Some(ranges);
    element
}

/// A style to reuse (a design system's card, a team's toolbar), built with
/// the same methods as an element and applied with `.refine_style(..)`.
pub fn style() -> StyleRefinement {
    StyleRefinement::default()
}

/// Fixed text.
#[track_caller]
pub fn label<'b>(words: impl Into<super::Text>) -> Element<'b> { words.into().element() }

/// Words a component already holds, shown as they are.
#[track_caller]
pub(crate) fn plain<'b>(s: impl AsRef<str>) -> Element<'b> {
    let s = String::from(s.as_ref());
    text(move |_| s.clone())
}

/// A plain button: a box with the button role, focusable, with a pointer
/// cursor, activated by clicks and the keyboard (`on_click`); its children
/// are its content and name. The kit's styled one is `components::Button`.
#[track_caller]
pub fn button<'b>() -> Element<'b> { div().role(crate::a11y::Role::Button).focusable().cursor_pointer() }

impl<'b> Element<'b> {
    /// Records `site` as where it was built (a component's caller, not
    /// the line inside the component that makes its element).
    pub(crate) fn made_at(mut self, site: &'static core::panic::Location<'static>) -> Self { self.made_at = site; self }
    pub fn child(mut self, child: impl IntoView<'b>) -> Self { self.children.push(child.into_view()); self }
    /// A child per element of `items`, keyed by `key` ([`each`]):
    /// `column().each(move |cx| 0..cx[count], |i| *i, |Row { item, .. }| ..)`.
    pub fn each<K: Ord + Clone + 'static, V: PartialEq + Clone + 'static, I: IntoIterator<Item = V>>(
        self,
        items: impl Fn(&Ctx) -> I + 'b,
        key: impl Fn(&V) -> K + 'b,
        row: impl for<'a, 'c> Fn(crate::rx::Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
    ) -> Self {
        self.child(crate::rx::each(items, key, row))
    }
    /// Each of `children`, in order.
    pub fn children<V: IntoView<'b>>(mut self, children: impl IntoIterator<Item = V>) -> Self { self.children.extend(children.into_iter().map(IntoView::into_view)); self }
    /// Its id: `key` under the id scope it mounts in ([`id_scope`]), so a
    /// component's ids do not collide when it mounts twice.
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
    /// The id a component was given ([`Control`](crate::rx::components::Control)), on this element.
    pub fn named(mut self, id: Option<crate::name::NameId>) -> Self { if id.is_some() { self.id = id; } self }
    /// A kit part's id (`Part::Close`): named under the component that owns
    /// it, the nearest ancestor with an id (in a portal, the portal's
    /// owner), so `<dialog id> / Part::Close` finds a dialog's close button.
    pub fn part(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self.part = true; self }
    /// Runs `f` when it is clicked (or activated from the keyboard).
    pub fn on_click(self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click_event(move |cx, _| f(cx)) }
    /// `on_click`, with the event: where, which modifiers, `stop_propagation`.
    pub fn on_click_event(self, f: impl Fn(&mut Ui<'b>, &crate::events::ClickEvent) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(f); h.click.push(Box::new(move |e| call(id, e))) })
    }
    pub fn on_mouse_down(self, button: crate::events::MouseButton, f: impl Fn(&mut Ui<'b>, &crate::events::PointerEvent) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(f); h.mouse_down.push((button, Box::new(move |e| call(id, e)))) })
    }
    pub fn on_mouse_up(self, button: crate::events::MouseButton, f: impl Fn(&mut Ui<'b>, &crate::events::PointerEvent) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(f); h.mouse_up.push((button, Box::new(move |e| call(id, e)))) })
    }
    pub fn on_mouse_move(self, f: impl Fn(&mut Ui<'b>, &crate::events::PointerEvent) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(f); h.mouse_move.push(Box::new(move |e| call(id, e))) })
    }
    /// A drag that starts on this element: `f` hears its start (a left
    /// press here), each move while the button is held, wherever the
    /// pointer goes, with how far it has gone since the press, and its end.
    /// The press is not passed on, so an element around this one with a
    /// drag of its own (a frame around a shape) does not start one too.
    pub fn on_drag(self, f: impl Fn(&mut Ui<'b>, &crate::events::Drag) + 'b) -> Self {
        use crate::events::{Drag, DragPhase, MouseButton, PointerEvent};
        self.bind(move |h, cx| {
            let from: &'b core::cell::Cell<Option<(f32, f32)>> = cx.alloc(core::cell::Cell::new(None));
            let f: &'b dyn Fn(&mut Ui<'b>, &Drag) = cx.alloc(f);
            let drag = move |phase, e: &PointerEvent, at: (f32, f32)| Drag { phase, delta: (e.position.0 - at.0, e.position.1 - at.1), position: e.position, modifiers: e.modifiers };
            let down = cx.handler(move |cx, e: &PointerEvent| {
                from.set(Some(e.position));
                e.stop_propagation();
                f(cx, &drag(DragPhase::Start, e, e.position));
            });
            let moved = cx.handler(move |cx, e: &PointerEvent| if let Some(at) = from.get() && e.pressed { f(cx, &drag(DragPhase::Move, e, at)) });
            let up = cx.handler(move |cx, e: &PointerEvent| if let Some(at) = from.take() { f(cx, &drag(DragPhase::End, e, at)) });
            h.mouse_down.push((MouseButton::Left, Box::new(move |e| call(down, e))));
            h.mouse_move.push(Box::new(move |e| call(moved, e)));
            h.mouse_up.push((MouseButton::Left, Box::new(move |e| call(up, e))));
        })
    }
    pub fn on_hover(self, f: impl Fn(&mut Ui<'b>, bool) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(move |cx, on: &bool| f(cx, *on)); h.hover.push(Box::new(move |on| call(id, &on))) })
    }
    pub fn on_scroll_wheel(self, f: impl Fn(&mut Ui<'b>, &crate::events::WheelEvent) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(f); h.wheel.push(Box::new(move |e| call(id, e))) })
    }
    pub fn on_key_down(self, f: impl Fn(&mut Ui<'b>, &crate::events::KeyEvent) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(f); h.key_down.push(Box::new(move |e| call(id, e))) })
    }
    /// Runs `f` when `action` (`keymap::Action`) runs here: by its
    /// shortcut, or from a menu item naming it, while focus is in this
    /// element.
    pub fn on_action(self, action: impl crate::keymap::Action, f: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        let name = crate::name::intern(&action);
        self.bind(move |h, cx| { let id = cx.handler(move |cx, (): &()| f(cx)); h.actions.push((name, Box::new(move || call(id, &())))) })
    }
    /// Text typed while it has focus.
    pub fn on_text(self, f: impl Fn(&mut Ui<'b>, &str) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(move |cx, t: &String| f(cx, t)); h.text.push(Box::new(move |t| call(id, &String::from(t)))) })
    }
    pub fn on_focus(self, f: impl Fn(&mut Ui<'b>, bool) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(move |cx, on: &bool| f(cx, *on)); h.focus.push(Box::new(move |on| call(id, &on))) })
    }
    /// A drag source: a press on it moved past a few pixels starts a drag
    /// carrying `f`'s data (it is in `State::Dragging` meanwhile), dropped
    /// where the pointer is released (`on_drop`).
    pub fn drag_data(self, f: impl Fn(&Ctx) -> crate::events::DragData + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(move |cx, slot: &crate::events::DragSlot| slot.set(f(cx.cx()))); h.drag.push(Box::new(move |slot| call(id, slot))) })
    }
    /// Takes what is dropped on it: a drag from the app, or files from the
    /// desktop (`events::drop_data`).
    pub fn on_drop(self, f: impl Fn(&mut Ui<'b>, &crate::events::DropEvent) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(f); h.drop.push(Box::new(move |e| call(id, e))) })
    }
    /// Runs `f` when focus comes inside it (`true`: it or a descendant
    /// took focus) and when focus leaves it.
    pub fn on_focus_within(self, f: impl Fn(&mut Ui<'b>, bool) + 'b) -> Self {
        self.bind(move |h, cx| { let id = cx.handler(move |cx, on: &bool| f(cx, *on)); h.focus_within.push(Box::new(move |on| call(id, &on))) })
    }
    fn bind(mut self, bind: impl FnOnce(&mut crate::events::Handlers<'static>, &mut Ui<'b>) + 'b) -> Self {
        self.handlers.push(Box::new(bind));
        self
    }
    /// Adds `child` with item properties for this sequence: how it grows,
    /// shrinks and aligns in it (`.item(search, |it| it.flex_1())`). Item
    /// properties are the parent's to set, typed by its arrangement (a grid
    /// item takes others), so they are not methods of the child.
    #[doc(alias = "flex_1")]
    #[doc(alias = "grow")]
    #[doc(alias = "flex_grow")]
    #[doc(alias = "shrink")]
    #[doc(alias = "align_self")]
    pub fn item(mut self, mut child: Element<'b>, f: impl FnOnce(crate::view::arrange::AnyItem<'static>) -> crate::view::arrange::AnyItem<'static>) -> Self {
        use crate::view::arrange::ItemBuilder;
        let spec = f(crate::view::arrange::AnyItem::empty()).into_spec();
        child.style.refine(&spec.base);
        self.children.push(child.into());
        self
    }
    /// Places this overlay element next to the element in `to` (a
    /// [`Ui::node_ref`]), on `placement`'s side, `gap` pixels away.
    pub fn anchored(mut self, to: &'b Input<'static, Option<crate::view::ElementRef>>, placement: crate::graph::Placement, gap: f32) -> Self { self.overlay_part().anchor = Some((Some(to), placement, gap)); self }
    /// Centers this overlay element in the window, as a dialog.
    /// Paint this element with `paint`, given its size; it repaints when a
    /// cell it reads changes (read [`time`] to animate).
    pub fn paint(mut self, paint: impl Fn(&Ctx, &mut crate::paint::Canvas, crate::paint::Bounds) + 'b) -> Self { self.drawing_part().canvas = Some(Box::new(paint)); self }
    /// A style while `condition` holds on the graph's state: its own state
    /// (`State::Checked`), a group's or a peer's (`Condition::group`),
    /// a layout fact, a container's size. Conditions apply in the order
    /// written, over the element's own and reactive styles and under its
    /// hover, focus and pressed styles ([`Element`]'s precedence).
    pub fn when_state(mut self, condition: impl Into<crate::condition::Condition>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        let condition = condition.into();
        match self.conditions.iter_mut().find(|(known, _)| *known == condition) {
            Some((_, style)) => *style = f(core::mem::take(style)),
            None => self.conditions.push((condition, f(StyleRefinement::default()))),
        }
        self
    }
    /// A style while the nearest container passes `query`.
    pub fn when_container(self, query: crate::condition::ContainerQuery, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self { self.when_state(query, f) }
    /// Names a group, whose states its descendants can style with.
    pub fn group(mut self, name: impl crate::name::Names<crate::name::kind::Group>) -> Self { self.names[0] = Some(crate::name::intern(&name)); self }
    /// Names a peer: later siblings style themselves by its states.
    pub fn peer(mut self, name: impl crate::name::Names<crate::name::kind::Peer>) -> Self { self.names[1] = Some(crate::name::intern(&name)); self }
    /// Names a container, for container conditions.
    pub fn container(mut self, name: impl crate::name::Names<crate::name::kind::Container>) -> Self { self.names[2] = Some(crate::name::intern(&name)); self }
    /// A style while the pointer is over the nearest ancestor in group `name`.
    pub fn group_hover(self, name: impl crate::name::Names<crate::name::kind::Group>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self { self.when_state(crate::a11y::State::group(name, crate::a11y::State::Hover), f) }
    /// A style while focus is in the nearest ancestor in group `name`.
    pub fn group_focus_within(self, name: impl crate::name::Names<crate::name::kind::Group>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self { self.when_state(crate::a11y::State::group(name, crate::a11y::State::FocusWithin), f) }
    /// A style while the nearest ancestor in group `name` is pressed.
    pub fn group_active(self, name: impl crate::name::Names<crate::name::kind::Group>, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self { self.when_state(crate::a11y::State::group(name, crate::a11y::State::Pressed), f) }
    /// A style while preference `key` is on (`choose_pref`):
    /// `.when_pref(Density::Compact, |s| s.py_1())`.
    pub fn when_pref<K: crate::name::Names<crate::name::kind::Pref> + Copy + 'b>(self, key: K, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        // A condition on the graph's state, as the old API's: the frame
        // re-checks it after each settle.
        self.when_state(crate::condition::Condition::pref(key), f)
    }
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
    pub fn scroll_offset(mut self, cell: &'b Input<'static, (f32, f32)>) -> Self { self.scrolling_part().scroll_offset = Some(cell); if self.scrolling_part().scroll.is_none() { self.scrolling_part().scroll = Some((false, true)); } self }
    /// Place this overlay element at a point (a context menu's), following
    /// the cell.
    pub fn anchored_at(mut self, point: &'b Input<'static, (f32, f32)>, placement: crate::graph::Placement) -> Self { self.overlay_part().anchor = Some((None, placement, 0.0)); self.overlay_part().anchor_point = Some(point); self }
    pub fn centered(mut self) -> Self { self.overlay_part().anchor = Some((None, crate::graph::Placement::Center, 0.0)); self }
    /// A modal: focus enters it, Tab stays inside, and focus goes back to
    /// what opened it when it goes.
    pub fn modal(mut self) -> Self { self.overlay_part().modal = Some(true); self }
    /// A focus scope that does not keep Tab inside (a menu): focus enters
    /// it when it opens and returns when it goes.
    pub fn focus_scope(mut self) -> Self { self.overlay_part().modal = Some(false); self }
    /// Runs `f` on a press outside it or Escape (an overlay's dismissal).
    pub fn on_dismiss(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.overlay_part().dismiss = Some(Box::new(f)); self }
    /// Writes its laid-out bounds to `cell` after each layout that moves it
    /// ([`Ui::bounds_cell`]).
    pub fn bounds(mut self, cell: &'b Input<'static, crate::paint::Bounds>) -> Self { self.bounds = Some((cell, false)); self }
    /// Its bounds in the content of the scroll container it is in, as a
    /// cell: where it is in what scrolls, which scrolling does not change
    /// (a list's anchoring rule reads it).
    pub fn bounds_in_content(mut self, cell: &'b Input<'static, crate::paint::Bounds>) -> Self { self.bounds = Some((cell, true)); self }
    /// Fills `slot` with this element while it is mounted ([`Ui::node_ref`]).
    pub fn node_ref(mut self, slot: &'b Input<'static, Option<crate::view::ElementRef>>) -> Self { self.node_ref = Some(slot); self }
    /// Whether Tab stops at it, following `f` (a group's one stop).
    pub fn tab_stop(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.tab_stop = Some(Box::new(f)); self }
    /// Its role for assistive technology (`Role::Button`, …).
    pub fn role(mut self, role: crate::a11y::Role) -> Self { self.semantics_part().role = Some(role); self }
    /// The address a link goes to, for assistive technology.
    pub fn href(mut self, href: &str) -> Self { self.semantics_part().href = Some(String::from(href)); self }
    /// A range's value, minimum and maximum (a progress bar, a slider),
    /// following `f`.
    pub fn aria_value(mut self, f: impl Fn(&Ctx) -> Option<[f32; 3]> + 'b) -> Self { self.semantics_part().value = Some(Box::new(f)); self }
    /// Its value as assistive technology reads it, following cells (a
    /// combobox's chosen item).
    pub fn aria_value_text(self, f: impl Fn(&Ctx) -> String + 'b) -> Self {
        let mut this = self;
        this.semantics_part().value_text = Some(Box::new(f));
        this
    }
    /// Its accessible name, when its text does not say it.
    pub fn aria_label(mut self, label: impl Into<crate::rx::Text>) -> Self {
        let label = label.into();
        // A message's name is found by its key in any language.
        if let Some((key, _)) = label.message_parts() { self.semantics_part().label_message = Some(key); }
        self.semantics_part().label = Some(label.into_words());
        self
    }
    /// A description assistive technology reads after the name: a field's
    /// hint or format (`aria-description`).
    pub fn aria_description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.semantics_part().description = Some(text.into().into_words()); self }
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
        use crate::style::Styled as _;
        if let Some((w, h)) = crate::image::size(image) {
            if self.style.width.is_none() { self = self.w(crate::style::px(w as f32)); }
            if self.style.height.is_none() { self = self.h(crate::style::px(h as f32)); }
        }
        self.drawing_part().image = Some(image);
        if self.semantics_part().role.is_none() { self.semantics_part().role = Some(crate::a11y::Role::Image); }
        self
    }
    pub fn live(mut self) -> Self {
        self.semantics_part().live = true;
        if self.semantics_part().role.is_none() { self.semantics_part().role = Some(crate::a11y::Role::Status); }
        self
    }
    /// Its name for assistive technology from a message: its text, and its
    /// key, so tests find it by the message (an icon button's).
    pub fn aria_label_message(mut self, message: impl crate::name::Message) -> Self {
        // The plain text: isolate marks are for text the graph lays out.
        let (text, _) = crate::strings::strip_isolates(&crate::strings::marked_text(&message));
        self.semantics_part().label = Some(text);
        self.semantics_part().label_message = Some(crate::name::intern(&message));
        self
    }
    /// A state (`Disabled`, `Selected`, `Checked`…) that follows `f`: what
    /// assistive technology reads, and state styles match.
    /// In state `key` while `f` holds: a kit state (`State::Checked`, which
    /// assistive technology also hears) or the app's own (`impl Names<kind::State>`),
    /// for `when_state` conditions here and in groups and peers.
    pub fn state(mut self, key: impl crate::name::Names<crate::name::kind::State> + 'static, f: impl Fn(&Ctx) -> bool + 'b) -> Self {
        match (&key as &dyn core::any::Any).downcast_ref::<crate::a11y::State>() {
            Some(state) => self.flags.push((*state, Box::new(f))),
            None => self.app_states.push((crate::condition::state_bit(&key), Box::new(f))),
        }
        self
    }
    /// Ease `props` when they change, over `motion`'s duration (a motion
    /// token, retuned by the theme and reduced motion), as CSS `transition`
    /// does: `.transition(Props::OPACITY | Props::TRANSFORM, Motion::Normal)`.
    pub fn transition(mut self, props: crate::motion::Props, motion: crate::motion::Motion) -> Self { self.transition = Some((props, motion)); self }
    /// Inert while `f` holds: it and what is in it take no pointer, focus
    /// or reading (an overlay on its way out).
    pub fn inert(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.overlay_part().inert = Some(Box::new(f)); self }
    /// Checked while `f` holds.
    pub fn checked(self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.state(crate::a11y::State::Checked, f) }
    /// Selected while `f` holds (the chosen tab, option or row).
    pub fn selected(self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.state(crate::a11y::State::Selected, f) }
    /// Expanded while `f` holds (a disclosure's trigger).
    pub fn expanded(self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.state(crate::a11y::State::Expanded, f) }
    /// Disabled while `f` holds.
    pub fn disabled(self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.state(crate::a11y::State::Disabled, f) }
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
    /// Adds `child` out of the flow, placed by its insets
    /// (`.overlay(mark, |at| at.top(px(-8.0)).right(px(-8.0)))`).
    pub fn overlay(mut self, mut child: Element<'b>, f: impl FnOnce(crate::view::arrange::OverlayItem<'static>) -> crate::view::arrange::OverlayItem<'static>) -> Self {
        use crate::view::arrange::ItemBuilder;
        let spec = f(crate::view::arrange::OverlayItem::out_of_flow()).into_spec();
        child.style.refine(&spec.base);
        self.children.push(child.into());
        self
    }
    /// Style while the pointer is over it (not while disabled). It wins over
    /// the element's other styles and conditions; focus and pressed win over
    /// it ([`Element`]'s precedence).
    pub fn hover(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self { self.set_state_style(HOVER, Some(f(StyleRefinement::default()))); self }
    /// Style while it has focus. It wins over hover and the element's other
    /// styles; pressed wins over it ([`Element`]'s precedence).
    pub fn focus(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self { self.set_state_style(FOCUS, Some(f(StyleRefinement::default()))); self }
    /// Style while it is pressed (not while disabled). It wins over every
    /// other style of the element ([`Element`]'s precedence).
    pub fn active(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self { self.set_state_style(ACTIVE, Some(f(StyleRefinement::default()))); self }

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
    /// Style that follows cells: `f` gets the style so far and returns it
    /// changed, and re-runs when what it reads changes.
    pub fn style_with(mut self, f: impl Fn(&Ctx, StyleRefinement) -> StyleRefinement + 'b) -> Self {
        self.reactive.push(Box::new(f));
        self
    }
    /// Out of its parent's flow, at insets that follow cells: a shape on a
    /// canvas, a pinned row, a slider's thumb
    /// (`placed_with(move |cx, at| at.left(px(cx[x])).top(px(cx[y])))`).
    /// `.overlay` places a child the parent adds; this places the element
    /// itself, wherever it is a child (a list's row).
    pub fn placed_with(self, f: impl Fn(&Ctx, crate::view::arrange::OverlayItem<'static>) -> crate::view::arrange::OverlayItem<'static> + 'b) -> Self {
        use crate::view::arrange::{ItemBuilder, OverlayItem};
        self.style_with(move |cx, mut s| { s.refine(&f(cx, OverlayItem::out_of_flow()).into_spec().base); s })
    }
}

impl<'b> View<'b> {
    /// A component's view: `f` runs when it mounts, in the scope it
    /// mounts in.
    pub(crate) fn from_component(f: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> Self { View(Inner::Component(Box::new(f))) }
}

impl<'b> From<Element<'b>> for View<'b> {
    fn from(element: Element<'b>) -> Self { View(Inner::Element(Box::new(element))) }
}

/// Words as a child: `.child(Text::data(name))`; a message is `label(M::Save)` (or `msg`).
impl<'b> From<super::Text> for View<'b> {
    fn from(text: super::Text) -> Self { text.element().into() }
}

/// `element` taken out of its parent's flow and placed by `at`'s insets
/// against the nearest positioned box (in a [`portal`]: the window):
/// `out_of_flow(toast, |at| at.right(px(16.0)).bottom(px(16.0)))`.
pub fn out_of_flow<'b>(element: Element<'b>, at: impl FnOnce(crate::view::arrange::OverlayItem<'static>) -> crate::view::arrange::OverlayItem<'static>) -> Element<'b> {
    use crate::view::arrange::{ItemBuilder, OverlayItem};
    let mut element = element;
    element.style.refine(&at(OverlayItem::out_of_flow()).into_spec().base);
    element
}

// Each view type is a child (`IntoView`), named one by one so that a
// type that is not gets the trait's own message.
impl<'b> IntoView<'b> for Element<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for super::Text { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for View<'b> { fn into_view(self) -> View<'b> { self } }
