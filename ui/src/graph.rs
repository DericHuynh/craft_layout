//! The element graph: craft_layout's [`LayoutTree`], with each element's
//! visual data stored as its layout node's context. There is no separate
//! element tree: structure, layout parameters and solved rectangles live in
//! the layout graph, and painting and hit testing walk it directly.
//!
//! Layout is incremental: a binding that changes an element's style updates
//! that node's parameters, and the batch scheduler re-evaluates only the
//! sizes they reach. Text is shaped once per string (see [`crate::text`]) and
//! measured from the node's shaped block.
#![deny(unused_must_use)]

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::{Bounds, CanvasOp};
use crate::reactive::RawSignal;
use crate::style::{Display, NodeKind, ParamsContext, ResolvedText, Rgba, Style, Transform, content_sized, layout_params};
use crate::text::{TextBlock, TextFormat, TextSystem};
use alloc::rc::Rc;
use core::cell::{Cell, RefCell};
use craft_layout::{Anchor, Axis, Destination, LayoutTree, NodeId, Pos, Size, Xy};

mod frame;
mod inputs;
use crate::invalidation::class;
use inputs::Watched;
pub(crate) use inputs::Change;
pub use frame::Frame;
#[cfg(feature = "std")]
pub(crate) use frame::{FullPaint, check_frame};
use crate::damage::IRect;

/// An element: a node of the layout graph. Copying one costs nothing.
pub type El = NodeId;

/// Interaction state bits.
pub(crate) const HOVER: u8 = 1;
pub(crate) const ACTIVE: u8 = 2;
pub(crate) const FOCUS: u8 = 4;
/// Focus that came from the keyboard: it shows a focus ring.
pub(crate) const FOCUS_VISIBLE: u8 = 8;

pub(crate) use crate::reactive::attach::{Attached, ElementText};

pub(crate) fn transform_text(text: &str, transform: Transform) -> String {
    match transform {
        Transform::None => text.to_string(),
        Transform::Upper => text.to_uppercase(),
        Transform::Lower => text.to_lowercase(),
        Transform::Capitalize => text
            .split(' ')
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + chars.as_str())
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// A stroked or filled icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IconPaint {
    pub data: &'static str,
    pub stroke_width: f32,
    pub fill: bool,
}

/// Where an anchored overlay sits relative to its trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Top,
    TopStart,
    TopEnd,
    Bottom,
    BottomStart,
    BottomEnd,
    Left,
    LeftStart,
    Right,
    RightStart,
    /// The center of the window, as a dialog.
    Center,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AnchorSpec {
    pub to: Option<El>,
    pub placement: Placement,
    pub gap: f32,
    /// A fixed point instead of an element, as a context menu's.
    pub point: Option<(f32, f32)>,
}

/// A scroll container's state.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Scroll {
    pub x: bool,
    pub y: bool,
    /// Always within `[0, max]` on each axis (`clamp_offset`): only
    /// `Graph::scroll_to` writes it, and layouts re-clamp it.
    pub offset: (f32, f32),
    /// The furthest the content can scroll, as of the last layout.
    pub max: (f32, f32),
    pub setter: Option<RawSignal<(f32, f32)>>,
}

/// `v` within `[0, max]`, for any floats: NaN becomes 0, and a maximum
/// that is not a positive finite number allows only 0.
pub(crate) fn clamp_offset(v: f32, max: f32) -> f32 {
    let max = if max.is_finite() && max > 0.0 { max } else { 0.0 };
    if v > 0.0 {
        if v < max { v } else { max }
    } else {
        0.0
    }
}

/// The styles stored most recently, shared by every element styled the same
/// way: a list of rows built from one template stores its styles once.
#[derive(Default)]
struct Styles {
    recent: Vec<Rc<Style>>,
    next: usize,
}

impl Styles {
    const KEEP: usize = 16;

    fn intern(&mut self, style: Style) -> Rc<Style> {
        if let Some(shared) = self.recent.iter().find(|shared| ***shared == style) {
            return shared.clone();
        }
        let shared = Rc::new(style);
        if self.recent.len() < Self::KEEP {
            self.recent.push(shared.clone());
        } else {
            self.recent[self.next] = shared.clone();
            self.next = (self.next + 1) % Self::KEEP;
        }
        shared
    }
}

/// Frames in a row with bounds changes left over before that is reported
/// as a feedback loop.
const LOOP_FRAMES: u32 = 3;

/// An element's visual data: the context of its layout node.
pub(crate) struct Node {
    pub kind: NodeKind,
    pub state: u8,
    pub focusable: bool,
    /// Focusable, but Tab passes over it (a roving tab stop: arrows move
    /// focus within a group, which has one stop).
    pub skip_tab: bool,
    /// Shown but not there for the user: content leaving with an exit
    /// transition. Its subtree takes no pointer events, focus or reading.
    pub inert: bool,
    /// What the next frame needs for it (`frame::dirty` flags); on the
    /// dirty list when nonzero.
    queued: u8,
    // Paint inputs (`inputs::Watched`): every write is noted.
    pub hidden: Watched<bool, { class::VISIBILITY }>,
    /// Whether the style sets any text property; painting passes the
    /// inherited text style through unchanged otherwise.
    sets_text: Watched<bool, { class::INHERITED }>,
    /// How many children have a nonzero z-index; painting sorts only then.
    /// Saturates and then stays at `u16::MAX`: painting then always sorts.
    z_children: u16,
    /// The frame that last recomputed its segment (frame numbers modulo
    /// 2^32: only compared for equality with the current frame).
    painted: u32,
    /// The frame in which it moved in paint order or scrolled: what it and
    /// its descendants show moved.
    moved: u32,
    /// Shared with every element styled the same way (`Styles`).
    pub style: Watched<Rc<Style>, { u32::MAX }>,
    /// Device pixels, in its content space, covering the element's bounds
    /// and the footprints of it and its descendants, as of the last frame
    /// (possibly larger; a clipping element's children stay within its
    /// bounds). Frames skip subtrees whose extent misses the damage; hit
    /// testing skips those whose extent misses the point.
    extent: Cell<IRect>,
    /// The element's own paint operations, as of the last frame.
    segment: frame::Segment,
    /// Its children by extent, for walks over many children; rebuilt after
    /// a child's extent, the children or their order change.
    index: Cell<Option<Rc<frame::ChildIndex>>>,
    /// Text content, for text elements.
    text_part: Option<Box<TextPart>>,
    /// Everything else an element may set, stored only once it sets any.
    extra: Option<Box<Extra>>,
}

/// A text element's content: its text, and the text shaped with its
/// inherited style.
#[derive(Default)]
pub(crate) struct TextPart {
    pub text: Watched<ElementText, { class::TEXT }>,
    block: Watched<Option<TextBlock>, { class::TEXT }>,
    text_style: Watched<ResolvedText, { class::TEXT }>,
}

/// What few elements set: handlers and identity, interaction signals,
/// scrolling, drawings and anchoring.
#[derive(Default)]
pub(crate) struct Extra {
    /// In the arena of the scope that mounted the element, which removes
    /// the element before freeing it.
    pub handlers: Option<Attached<crate::events::Handlers<'static>>>,
    pub id: Option<ElementText>,
    pub group: Option<ElementText>,
    state_signal: Option<RawSignal<u8>>,
    pub scroll: Watched<Option<Scroll>, { class::SCROLL_SETUP }>,
    pub canvas: Watched<Option<Rc<Vec<CanvasOp>>>, { class::CREATED }>,
    pub icon: Watched<Option<IconPaint>, { class::CREATED }>,
    bounds_signal: Option<RawSignal<Bounds>>,
    pub anchor: Option<AnchorSpec>,
    anchor_position: Option<(f32, f32)>,
    /// As `handlers`.
    pub dismiss: Option<Attached<Box<dyn Fn()>>>,
    /// Declared accessibility semantics (`.role`, `.aria_label`).
    pub semantics: Option<Box<crate::a11y::Semantics>>,
    /// Its accessibility id, once the tree has exposed it (0 before).
    pub a11y_id: u64,
}

/// One fewer z-indexed child, unless the count saturated (it no longer
/// knows how many there are).
fn z_less(count: u16) -> u16 {
    if count == u16::MAX { count } else { count.saturating_sub(1) }
}

impl Node {
    #[inline]
    pub(crate) fn extra(&self) -> Option<&Extra> {
        self.extra.as_deref()
    }

    /// The element's `Extra`, made when it first sets anything in it.
    #[inline]
    pub(crate) fn extra_mut(&mut self) -> &mut Extra {
        self.extra.get_or_insert_with(Default::default)
    }

    /// The element's `Extra` for a write that sets something (`set`), made
    /// if needed; for a write that clears, the one it has, if any.
    #[inline]
    fn extra_for(&mut self, set: bool) -> Option<&mut Extra> {
        if set { Some(self.extra_mut()) } else { self.extra.as_deref_mut() }
    }

    #[inline]
    fn text_part_mut(&mut self) -> &mut TextPart {
        self.text_part.get_or_insert_with(Default::default)
    }

    /// The element's text ("" without any).
    #[inline]
    pub(crate) fn text(&self) -> &str {
        self.text_part.as_ref().map_or("", |part| part.text.as_str())
    }

    #[inline]
    pub(crate) fn block(&self) -> Option<&TextBlock> {
        self.text_part.as_ref().and_then(|part| part.block.as_ref())
    }

    #[inline]
    pub(crate) fn text_style(&self) -> ResolvedText {
        self.text_part.as_ref().map_or_else(ResolvedText::default, |part| *part.text_style)
    }

    #[inline]
    pub(crate) fn scroll(&self) -> Option<Scroll> {
        self.extra().and_then(|extra| *extra.scroll)
    }

    #[inline]
    pub(crate) fn canvas(&self) -> Option<&Rc<Vec<CanvasOp>>> {
        self.extra().and_then(|extra| extra.canvas.as_ref())
    }

    #[inline]
    pub(crate) fn icon(&self) -> Option<IconPaint> {
        self.extra().and_then(|extra| *extra.icon)
    }

    #[inline]
    pub(crate) fn id(&self) -> Option<&str> {
        self.extra().and_then(|extra| extra.id.as_ref().map(ElementText::as_str))
    }

    #[inline]
    pub(crate) fn group(&self) -> Option<&str> {
        self.extra().and_then(|extra| extra.group.as_ref().map(ElementText::as_str))
    }

    #[inline]
    pub(crate) fn handlers(&self) -> Option<Attached<crate::events::Handlers<'static>>> {
        self.extra().and_then(|extra| extra.handlers)
    }

    #[inline]
    pub(crate) fn anchor(&self) -> Option<AnchorSpec> {
        self.extra().and_then(|extra| extra.anchor)
    }

    #[inline]
    fn anchor_position(&self) -> Option<(f32, f32)> {
        self.extra().and_then(|extra| extra.anchor_position)
    }

    #[inline]
    pub(crate) fn dismiss(&self) -> Option<Attached<Box<dyn Fn()>>> {
        self.extra().and_then(|extra| extra.dismiss)
    }

    #[inline]
    fn state_signal(&self) -> Option<RawSignal<u8>> {
        self.extra().and_then(|extra| extra.state_signal)
    }

    #[inline]
    fn bounds_signal(&self) -> Option<RawSignal<Bounds>> {
        self.extra().and_then(|extra| extra.bounds_signal)
    }
}

impl Node {
    fn new(kind: NodeKind, style: Rc<Style>) -> Self {
        Self {
            kind,
            state: 0,
            focusable: false,
            skip_tab: false,
            inert: false,
            queued: 0,
            hidden: Watched::new(false),
            sets_text: Watched::new(false),
            z_children: 0,
            painted: 0,
            moved: 0,
            style: Watched::new(style),
            extent: Cell::new(IRect::default()),
            segment: frame::Segment::default(),
            index: Cell::new(None),
            text_part: None,
            extra: None,
        }
    }
}

pub(crate) struct Graph {
    tree: LayoutTree<Node>,
    pub(crate) text: TextSystem,
    pub body: El,
    pub overlay: El,
    pub viewport: Xy<f32>,
    pub layout_dirty: bool,
    /// This frame's bounds-notification floor (`notify_rounds::deliver`):
    /// the next round delivers only to deeper elements.
    pub(crate) notify_floor: Option<u32>,
    /// Bounds changes this frame could not deliver, waiting for the next.
    pub(crate) notify_pending: bool,
    /// Frames in a row that ended with bounds changes left over. One is a
    /// cascade settling (a container query changing its own height); a
    /// run of them is a loop.
    pub(crate) pending_frames: u32,
    /// Exposed elements by accessibility id, and the next id to hand out.
    pub(crate) a11y_ids: alloc::collections::BTreeMap<u64, El>,
    pub(crate) next_a11y: u64,
    pub paint_dirty: bool,
    viewport_signal: RawSignal<Xy<f32>>,
    pub hovered: Vec<El>,
    pub pressed: Vec<El>,
    pub focused: Option<El>,
    /// Where focus goes after the focused element was removed with its
    /// overlay: the element the overlay is anchored to, and whether focus
    /// was visible. `app::settle` applies it.
    pub(crate) focus_return: Option<(El, bool)>,
    /// Open modal overlays, oldest first, each with what had focus when it
    /// opened. Tab stays inside the newest; closing it gives focus back.
    modals: Vec<(El, Option<El>, bool, bool)>,
    /// A modal that just opened: focus moves into it once it is built.
    pub(crate) modal_focus: Option<(El, bool)>,
    pub pointer: Option<(f32, f32)>,
    pub background: Rgba,
    // Registries, so a frame or a click never scans the whole graph.
    watched: Vec<El>,
    scrolled: Vec<El>,
    anchored: Vec<El>,
    dismissable: Vec<El>,
    /// Elements whose size reads the window (`w_screen`, `h_screen`).
    screen_sized: Vec<El>,
    /// Recently stored styles: elements styled alike share one.
    styles: Styles,
    /// Counts layouts and scrolls; the paint that recorded the extents saw
    /// `extents_epoch`.
    geometry_epoch: u64,
    extents_epoch: u64,
    /// Elements the next frame updates; their `queued` flags say how.
    dirty: Vec<El>,
    /// What the next frame repaints, in device pixels.
    damage: Vec<IRect>,
    /// Damage from segment diffs, which unchanged opaque fills painted later
    /// can cover.
    candidates: Vec<frame::Candidate>,
    /// Frames painted.
    frame: u64,
    /// The next frame repaints everything.
    full_repaint: bool,
    /// Device pixels per logical pixel.
    scale: f32,
    painted_theme: Option<Rc<crate::theme::Theme>>,
}

impl crate::routing::Key for El {
    #[inline(always)]
    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

/// A hit test of one device pixel over the element tree (`crate::hit`):
/// each element's bounds and extent in its content space, `places` holding
/// the shift of the element being searched (scroll containers move their
/// children by their rounded scroll shift, as painting does).
struct HitSearch<'a> {
    graph: &'a Graph,
    x: i32,
    y: i32,
    places: Vec<(i32, i32)>,
    lists: Vec<Vec<El>>,
}

impl HitSearch<'_> {
    fn holds(&self, r: &IRect) -> bool {
        let (dx, dy) = self.places.last().copied().unwrap_or_default();
        crate::space::holds(r, dx, dy, self.x, self.y)
    }
}

impl crate::hit::Hit for HitSearch<'_> {
    type Id = El;

    fn shows_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(Graph::exposed)
    }

    fn clips_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(frame::clips)
    }

    fn inside_at(&self, el: El) -> bool {
        frame::device_bounds(&self.graph.tree, el, self.graph.scale).is_some_and(|bounds| self.holds(&bounds))
    }

    fn in_extent_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(|data| self.holds(&data.extent.get()))
    }

    fn takes_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(|data| data.style.pointer_events && data.style.visible && data.kind != NodeKind::Anchor)
    }

    fn enter(&mut self, el: El) -> Vec<El> {
        let mut kids = self.lists.pop().unwrap_or_default();
        let shift = self.places.last().copied().unwrap_or_default();
        let Some(data) = self.graph.data(el) else {
            kids.clear();
            self.places.push(shift);
            return kids;
        };
        let (sx, sy) = frame::scroll_shift(data, self.graph.scale);
        self.places.push(crate::space::scrolled(shift.0, shift.1, sx, sy));
        Graph::paint_order(&self.graph.tree, el, data, &mut kids);
        kids
    }

    fn recycle(&mut self, kids: Vec<El>) {
        self.lists.push(kids);
    }

    fn leave(&mut self, _: El) {
        self.places.pop();
    }
}

/// The change classes a new style touches (`invalidation::class`): any
/// change may alter the element's own operations; the rest by field.
fn style_classes(old: &Style, new: &Style) -> u32 {
    let mut classes = class::VISUAL;
    if old.text != new.text || old.opacity != new.opacity {
        classes |= class::INHERITED;
    }
    if old.visible != new.visible || old.display != new.display {
        classes |= class::VISIBILITY;
    }
    if old.radius != new.radius {
        classes |= class::RADIUS;
    }
    if old.clip != new.clip {
        classes |= class::CLIP;
    }
    if old.z != new.z {
        classes |= class::Z;
    }
    classes
}

/// Whether a style's lengths read the window size.
fn reads_viewport(style: &Style) -> bool {
    use crate::style::Length::Screen;
    style.width == Screen
        || style.height == Screen
        || [style.min_w, style.min_h, style.max_w, style.max_h].contains(&Some(Screen))
}

crate::local::ui_local! {
    static GRAPH: RefCell<Option<Graph>> = RefCell::new(None);
}

// Graph mutations waiting for the graph (`send`).
crate::local::ui_local! {
    static COMMANDS: RefCell<Vec<Command>> = RefCell::new(Vec::new());
}

/// Run `f` on the installed graph, or return `None` when there is none or it
/// is busy (an access from inside another, which the runtime never makes:
/// no user code, reactive flush or scheduler runs while the graph is
/// borrowed, see `reactive::request_flush`). Queued commands are applied
/// before and after `f`, so `f` sees every mutation sent before it.
pub(crate) fn with<R>(f: impl FnOnce(&mut Graph) -> R) -> Option<R> {
    let result = GRAPH.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        let graph = guard.as_mut()?;
        graph.apply_commands();
        let result = f(graph);
        graph.apply_commands();
        Some(result)
    });
    // Writes made while the graph was borrowed asked for a flush; ask now.
    crate::reactive::resume_scheduler();
    result
}

/// Apply the queued commands now, without asking the scheduler for
/// anything: before scope memory is freed, since a queued command may hold
/// text borrowed from it. With no graph installed the commands can never
/// apply, and are dropped.
pub(crate) fn apply_pending() {
    let dropped = GRAPH.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else { return Vec::new() };
        match guard.as_mut() {
            Some(graph) => {
                graph.apply_commands();
                Vec::new()
            }
            None => COMMANDS.with(|commands| core::mem::take(&mut *commands.borrow_mut())),
        }
    });
    drop(dropped);
}

/// Whether the graph is borrowed right now.
pub(crate) fn busy() -> bool {
    GRAPH.with(|cell| cell.try_borrow_mut().is_err())
}

/// A mutation of the element graph from view code: bindings, cleanups and
/// reconciliation queue these instead of borrowing the graph, so a mutation
/// made while the graph is borrowed (from a destructor, or a reentrant
/// flush) waits for the borrow to end instead of failing.
pub(crate) enum Command {
    Text(El, ElementText),
    Style(El, Box<Style>),
    Hidden(El, bool),
    Canvas(El, Option<Rc<Vec<CanvasOp>>>),
    Anchor(El, Option<AnchorSpec>),
    Remove(El),
    Move(El, Option<El>),
    ScrollTo(El, (f32, f32)),
    /// A state assistive technology reads.
    State(El, crate::a11y::State, bool),
    /// A range's value, minimum and maximum, for assistive technology.
    Value(El, Option<[f32; 3]>),
    /// The value as text, for assistive technology.
    ValueText(El, ElementText),
    /// Whether Tab stops at a focusable element.
    TabStop(El, bool),
    /// Whether an element is inert (leaving): see `Node::inert`.
    Inert(El, bool),
    /// An overlay that takes focus when it opens and gives it back when
    /// it goes; with `trap`, Tab stays inside it meanwhile (a modal).
    FocusScope(El, bool),
}

/// Apply `command` to the graph now, after any queued before it, or queue it
/// while the graph is busy.
pub(crate) fn send(command: Command) {
    COMMANDS.with(|commands| commands.borrow_mut().push(command));
    let _ = with(|_| ());
}

impl Graph {
    fn apply_commands(&mut self) {
        while let Some(command) = COMMANDS.with(|commands| {
            let mut commands = commands.borrow_mut();
            (!commands.is_empty()).then(|| commands.remove(0))
        }) {
            match command {
                Command::Text(el, text) => self.set_text(el, text),
                Command::Style(el, style) => self.set_style(el, *style),
                Command::Hidden(el, hidden) => self.set_hidden(el, hidden),
                Command::Canvas(el, canvas) => self.set_canvas(el, canvas),
                Command::Anchor(el, anchor) => self.set_anchor(el, anchor),
                Command::Remove(el) => self.remove(el),
                Command::Move(el, before) => self.move_before(el, before),
                Command::ScrollTo(el, offset) => {
                    let current = self.data(el).and_then(|data| data.scroll()).map_or((0.0, 0.0), |scroll| scroll.offset);
                    crate::events::scroll_by(self, el, (offset.0 - current.0, offset.1 - current.1));
                }
                Command::Value(el, value) => {
                    if let Some(data) = self.data_mut(el) {
                        data.extra_mut().semantics.get_or_insert_with(Default::default).value = value;
                    }
                }
                Command::FocusScope(el, trap) => {
                    let visible = self.focused.and_then(|focused| self.data(focused)).is_some_and(|data| data.state & FOCUS_VISIBLE != 0);
                    self.modals.push((el, self.focused, visible, trap));
                    self.modal_focus = Some((el, visible));
                }
                Command::ValueText(el, text) => {
                    if let Some(data) = self.data_mut(el) {
                        data.extra_mut().semantics.get_or_insert_with(Default::default).value_text = Some(text);
                    }
                }
                Command::Inert(el, inert) => {
                    let was = self.data(el).is_some_and(|data| data.inert);
                    if let Some(data) = self.data_mut(el) {
                        data.inert = inert;
                    }
                    // Leaving: focus goes back now, not when it is removed.
                    if inert && !was {
                        self.release_focus(el);
                    }
                }
                Command::TabStop(el, stop) => {
                    if let Some(data) = self.data_mut(el) {
                        data.skip_tab = !stop;
                    }
                }
                Command::State(el, state, on) => {
                    if let Some(data) = self.data_mut(el) {
                        data.extra_mut().semantics.get_or_insert_with(Default::default).set(state, on);
                    }
                }
            }
        }
    }
}

pub(crate) fn installed() -> bool {
    GRAPH.with(|graph| graph.try_borrow().is_ok_and(|graph| graph.is_some()))
}

/// An element of no installed graph: every operation on it does nothing.
pub(crate) fn detached_root() -> El {
    LayoutTree::<Node>::new().root()
}

/// Install a fresh graph for a window of `width` × `height`. The text system
/// (fonts and shaping caches) carries over from the previous graph.
pub(crate) fn install(width: f32, height: f32) {
    let viewport = Xy::new(width, height);
    let viewport_signal = RawSignal::new(viewport);
    // Keep the fonts and shaping caches across graphs.
    let previous = GRAPH.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.take()));
    let released = previous.as_ref().map(Graph::signals);
    let text = previous.map(|graph| graph.text).or_else(|| SPARE_TEXT.with(|spare| spare.borrow_mut().take())).unwrap_or_else(TextSystem::new);
    if let Some(released) = released {
        released.release();
    }
    let mut tree: LayoutTree<Node> = LayoutTree::new();
    let body = tree.root();
    let body_style = Rc::new(Style::default());
    let body_params = layout_params(&body_style, None, &ParamsContext { kind: NodeKind::Body, viewport, hidden: false, nowrap: false, parent_fit: [false; 2] });
    // A fresh tree's root always takes these; the results carry nothing.
    let _ = tree.update_node_params(&body, body_params);
    let _ = tree.update_node_context(&body, Some(Node::new(NodeKind::Body, body_style)));
    let mut graph = Graph {
        tree,
        text,
        body,
        overlay: body,
        viewport,
        layout_dirty: true,
        notify_floor: None,
        notify_pending: false,
        pending_frames: 0,
        a11y_ids: alloc::collections::BTreeMap::new(),
        next_a11y: 1,
        paint_dirty: true,
        viewport_signal,
        hovered: Vec::new(),
        pressed: Vec::new(),
        focused: None,
        pointer: None,
        background: Rgba::WHITE,
        watched: Vec::new(),
        scrolled: Vec::new(),
        anchored: Vec::new(),
        dismissable: Vec::new(),
        focus_return: None,
        modals: Vec::new(),
        modal_focus: None,
        screen_sized: Vec::new(),
        styles: Styles::default(),
        geometry_epoch: 1,
        extents_epoch: 0,
        dirty: Vec::new(),
        damage: Vec::new(),
        candidates: Vec::new(),
        frame: 0,
        full_repaint: true,
        scale: 1.0,
        painted_theme: None,
    };
    graph.tree.track_moved(true);
    // The overlay layer: a window-sized absolute layer above everything,
    // which lets pointer events through except where its content is.
    if let Some(overlay) = graph.create(NodeKind::Box, body, None) {
        let mut style = Style { position: crate::style::Position::Absolute, pointer_events: false, ..Style::default() };
        style.inset = [Some(crate::style::Inset::Px(0.0)); 4];
        style.z = i32::MAX;
        graph.set_style(overlay, style);
        graph.overlay = overlay;
    }
    graph.take_pending_fonts();
    let replaced = GRAPH.with(|cell| cell.try_borrow_mut().ok().map(|mut slot| slot.replace(graph)));
    drop(replaced);
}

/// Remove the graph. Its text system stays for the next one.
pub(crate) fn uninstall() {
    // Taken out first and dropped after the borrow ends: dropping elements
    // can run code that reads the graph.
    let graph = GRAPH.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.take()));
    if let Some(graph) = graph {
        let signals = graph.signals();
        let Graph { text, tree, .. } = graph;
        SPARE_TEXT.with(|spare| *spare.borrow_mut() = Some(text));
        drop(tree);
        signals.release();
    }
}

/// The runtime signals a graph made: its viewport's and its elements'.
struct GraphSignals {
    viewport: RawSignal<Xy<f32>>,
    elements: Vec<(Option<RawSignal<u8>>, Option<RawSignal<Bounds>>)>,
}

impl GraphSignals {
    /// Dispose them: the graph that made them is gone.
    fn release(self) {
        self.viewport.dispose();
        for (state, bounds) in self.elements {
            state.iter().for_each(RawSignal::dispose);
            bounds.iter().for_each(RawSignal::dispose);
        }
    }
}

impl Graph {
    fn signals(&self) -> GraphSignals {
        let elements = self.all().into_iter().filter_map(|el| self.data(el)).map(|data| (data.state_signal(), data.bounds_signal())).collect();
        GraphSignals { viewport: self.viewport_signal, elements }
    }
}

crate::local::ui_local! {
    static SPARE_TEXT: RefCell<Option<TextSystem>> = RefCell::new(None);
}

pub(crate) fn clear_text_caches() {
    GRAPH.with(|cell| {
        if let Some(graph) = cell.borrow_mut().as_mut() {
            graph.text.clear_caches();
        }
    });
    SPARE_TEXT.with(|spare| {
        if let Some(text) = spare.borrow_mut().as_mut() {
            text.clear_caches();
        }
    });
}

/// The window size. Reactive.
pub fn viewport() -> Xy<f32> {
    with(|graph| graph.viewport_signal).and_then(|signal| signal.get()).unwrap_or(Xy::new(0.0, 0.0))
}

/// Add a font for text. Returns false when it cannot be read.
pub(crate) fn add_font(data: &'static [u8]) -> bool {
    if installed() {
        with(|graph| {
            graph.invalidate_all();
            let added = graph.text.add_font(data);
            if added {
                graph.reshape_all();
            }
            added
        })
        .unwrap_or(false)
    } else {
        // Fonts added before a UI exists go to the next one's text system.
        PENDING_FONTS.with(|fonts| fonts.borrow_mut().push(data));
        true
    }
}

crate::local::ui_local! {
    static PENDING_FONTS: RefCell<Vec<&'static [u8]>> = RefCell::new(Vec::new());
}

impl Graph {
    /// A font arrived: shape every text again, so text set in a fallback
    /// (or in nothing) takes it, and lay out what moves. Each reshaped text
    /// notes a text change, which `invalidation::flags_for` (verified)
    /// turns into the frame flags its readers need.
    fn reshape_all(&mut self) {
        let texts: Vec<El> = self.all().into_iter().filter(|&el| self.data(el).is_some_and(|data| data.kind == NodeKind::Text)).collect();
        self.text.clear_caches();
        for el in texts {
            self.refresh_text(el, true);
        }
    }

    fn take_pending_fonts(&mut self) {
        let fonts = PENDING_FONTS.with(|fonts| core::mem::take(&mut *fonts.borrow_mut()));
        for font in fonts {
            self.text.add_font(font);
        }
    }

    pub(crate) fn data(&self, el: El) -> Option<&Node> {
        self.tree.context(&el).ok().flatten()
    }

    pub(crate) fn data_mut(&mut self, el: El) -> Option<&mut Node> {
        self.tree.context_mut(&el).ok().flatten()
    }

    pub(crate) fn parent(&self, el: El) -> Option<El> {
        self.tree.parent(&el).ok().flatten()
    }

    /// `el`'s children, in order.
    pub(crate) fn children(&self, el: El) -> Vec<El> {
        self.tree.children(&el).map(|children| children.map(NodeId::from).collect()).unwrap_or_default()
    }

    /// A new element under `parent`, before `before` or last; `None` when
    /// `parent` is gone.
    pub(crate) fn create(&mut self, kind: NodeKind, parent: El, before: Option<El>) -> Option<El> {
        let style = self.styles.intern(Style::default());
        let parent_style = self.data(parent).map(|data| data.style.clone());
        let parent_fit = self.fit_of(parent);
        let params = layout_params(&style, parent_style.as_deref(), &ParamsContext { kind, viewport: self.viewport, hidden: false, nowrap: false, parent_fit });
        let child = self.tree.add_node_with_context(&parent, params, Node::new(kind, style)).ok()?;
        if let Some(before) = before.and_then(|before| before.as_child()) {
            let _ = self.tree.move_node(&child, Destination::Before(&before));
        }
        let el = NodeId::from(child);
        self.drop_index(parent);
        if kind == NodeKind::Text {
            self.refresh_text(el, true);
        }
        self.note_new(el, class::CREATED);
        self.layout_dirty = true;
        Some(el)
    }

    /// Remove `el` and its subtree.
    pub(crate) fn remove(&mut self, el: El) {
        let Some(child) = el.as_child() else { return };
        let parent = self.parent(el);
        if let Some(parent) = parent
            && self.data(el).is_some_and(|data| data.style.z != 0)
            && let Some(parent) = self.data_mut(parent)
        {
            parent.z_children = z_less(parent.z_children);
        }
        // The canvas still shows the subtree: repaint where it was.
        self.damage_removed(el);
        if let Some(parent) = parent {
            self.drop_index(parent);
        }
        self.release_focus(el);
        // The signals the graph made for the subtree go with it.
        let mut signals: Vec<(Option<RawSignal<u8>>, Option<RawSignal<Bounds>>)> = Vec::new();
        let mut stack = alloc::vec![el];
        while let Some(at) = stack.pop() {
            if let Some(data) = self.data(at) {
                signals.push((data.state_signal(), data.bounds_signal()));
            }
            stack.extend(self.children(at));
        }
        if self.tree.remove(&child).is_err() {
            return;
        }
        for (state, bounds) in signals {
            state.iter().for_each(RawSignal::dispose);
            bounds.iter().for_each(RawSignal::dispose);
        }
        let live = |tree: &LayoutTree<Node>, el: &El| tree.params(el).is_ok();
        self.hovered.retain(|el| live(&self.tree, el));
        self.pressed.retain(|el| live(&self.tree, el));
        if self.focused.is_some_and(|el| !live(&self.tree, &el)) {
            self.focused = None;
        }
        for registry in [&mut self.watched, &mut self.scrolled, &mut self.anchored, &mut self.dismissable, &mut self.screen_sized] {
            registry.retain(|el| live(&self.tree, el));
        }
        self.layout_dirty = true;
    }

    /// Move `el` before `before` under its parent, or last.
    pub(crate) fn move_before(&mut self, el: El, before: Option<El>) {
        let Some(child) = el.as_child() else { return };
        let result = match before.and_then(|before| before.as_child()) {
            Some(before) => self.tree.move_node(&child, Destination::Before(&before)),
            None => match self.parent(el) {
                Some(parent) => self.tree.move_node(&child, Destination::LastChildOf(&parent)),
                None => return,
            },
        };
        if result.is_err() {
            return;
        }
        if let Some(parent) = self.parent(el) {
            self.drop_index(parent);
        }
        // Its paint order changed: repaint it where it was and where it is.
        self.note_new(el, class::ORDER);
        self.layout_dirty = true;
    }

    pub(crate) fn set_style(&mut self, el: El, style: Style) {
        if self.data(el).is_none_or(|data| **data.style == style) {
            return;
        }
        let shared = self.styles.intern(style);
        let style = &*shared;
        let Some(data) = self.data_mut(el) else { return };
        let text_changed = data.style.text != style.text;
        let classes = style_classes(&data.style, &style);
        let z_change = (data.style.z != 0) != (style.z != 0);
        let (old_z, new_z) = (data.style.z, style.z);
        let raised = style.z != 0;
        let screen_sized = reads_viewport(&style);
        let sets_text = style.text != crate::style::TextStyle::default();
        let mut change = data.style.set_as(shared.clone(), classes);
        if *data.sets_text != sets_text {
            change = change.and(data.sets_text.set(sets_text));
        }
        if screen_sized && !self.screen_sized.contains(&el) {
            self.screen_sized.push(el);
        }
        if old_z != new_z
            && let Some(parent) = self.parent(el)
        {
            self.drop_index(parent);
        }
        if z_change
            && let Some(parent) = self.parent(el)
            && let Some(parent) = self.data_mut(parent)
        {
            if raised {
                parent.z_children = parent.z_children.saturating_add(1);
            } else {
                parent.z_children = z_less(parent.z_children);
            }
        }
        self.note(el, change);
        self.refresh_params(el);
        for child in self.children(el) {
            self.refresh_params(child);
        }
        if text_changed {
            self.refresh_text_subtree(el);
        }
    }

    pub(crate) fn set_text(&mut self, el: El, text: ElementText) {
        let Some(data) = self.data_mut(el) else { return };
        if data.text() == text.as_str() {
            return;
        }
        let change = data.text_part_mut().text.set(text);
        self.note(el, change);
        self.refresh_text(el, true);
    }

    pub(crate) fn set_hidden(&mut self, el: El, hidden: bool) {
        if let Some(data) = self.data_mut(el)
            && *data.hidden != hidden
        {
            let change = data.hidden.set(hidden);
            self.refresh_params(el);
            self.note(el, change);
        }
    }

    /// A paint input of `el` changed: queue what the next frame needs for
    /// it (`invalidation::flags_for`, verified).
    pub(crate) fn note(&mut self, el: El, change: Change) {
        let flags = crate::invalidation::flags_for(change.classes());
        if flags != 0 {
            self.invalidate_with(el, flags);
        }
    }

    /// A change to `el` other than a write of its paint inputs: its
    /// creation (`class::CREATED`) or its move among its siblings
    /// (`class::ORDER`).
    fn note_new(&mut self, el: El, classes: u32) {
        let flags = crate::invalidation::flags_for(classes);
        self.invalidate_with(el, flags);
    }

    pub(crate) fn set_anchor(&mut self, el: El, anchor: Option<AnchorSpec>) {
        if let Some(data) = self.data_mut(el) {
            if let Some(extra) = data.extra_for(anchor.is_some()) {
                extra.anchor = anchor;
                if anchor.is_none() {
                    extra.anchor_position = None;
                }
            }
            if anchor.is_some() && !self.anchored.contains(&el) {
                self.anchored.push(el);
            }
            self.layout_dirty = true;
        }
    }

    pub(crate) fn set_scroll(&mut self, el: El, scroll: Scroll) {
        if let Some(data) = self.data_mut(el) {
            let change = data.extra_mut().scroll.set(Some(scroll));
            self.scrolled.push(el);
            self.note(el, change);
        }
    }

    /// Scroll `el` to `offset` (a scroll container): its content moves.
    /// Clamped to what its content allows now (`clamp_offset`); nothing
    /// changes, and nothing repaints, if neither the offset nor the limit
    /// does.
    pub(crate) fn scroll_to(&mut self, el: El, offset: (f32, f32)) {
        let max = self.scroll_max(el);
        if let Some(data) = self.data_mut(el)
            && let Some(state) = data.scroll()
        {
            let offset = (clamp_offset(offset.0, max.0), clamp_offset(offset.1, max.1));
            if offset == state.offset && max == state.max {
                return;
            }
            let change = data.extra_mut().scroll.update_as(class::SCROLL, |scroll| {
                if let Some(state) = scroll {
                    state.offset = offset;
                    state.max = max;
                    if let Some(setter) = state.setter {
                        setter.set(offset);
                    }
                }
            });
            self.note(el, change);
        }
    }

    /// How far `el`'s content can scroll on each axis it scrolls: its
    /// content's size beyond its own, as laid out.
    pub(crate) fn scroll_max(&self, el: El) -> (f32, f32) {
        let Some(scroll) = self.data(el).and_then(|data| data.scroll()) else { return (0.0, 0.0) };
        let Some(bounds) = self.bounds(el) else { return (0.0, 0.0) };
        let (content_w, content_h) = self.content_size(el);
        let axis = |on: bool, content: f32, size: f32| if on { clamp_offset(content - size, f32::MAX) } else { 0.0 };
        (axis(scroll.x, content_w, bounds.width), axis(scroll.y, content_h, bounds.height))
    }

    /// Draw `icon` in `el`.
    pub(crate) fn set_icon(&mut self, el: El, icon: Option<IconPaint>) {
        if let Some(data) = self.data_mut(el)
            && let Some(extra) = data.extra_for(icon.is_some())
        {
            let change = extra.icon.set(icon);
            self.note(el, change);
        }
    }

    /// Draw `canvas` in `el`.
    pub(crate) fn set_canvas(&mut self, el: El, canvas: Option<Rc<Vec<CanvasOp>>>) {
        if let Some(data) = self.data_mut(el)
            && let Some(extra) = data.extra_for(canvas.is_some())
        {
            let change = extra.canvas.set(canvas);
            self.note(el, change);
        }
    }

    pub(crate) fn set_dismiss(&mut self, el: El, dismiss: Option<Attached<Box<dyn Fn()>>>) {
        if let Some(data) = self.data_mut(el) {
            let registered = data.dismiss().is_some();
            if let Some(extra) = data.extra_for(dismiss.is_some()) {
                extra.dismiss = dismiss;
            }
            if !registered && self.data(el).is_some_and(|data| data.dismiss().is_some()) {
                self.dismissable.push(el);
            }
        }
    }

    /// The dismissable layers that show, oldest first.
    pub(crate) fn dismissable(&self) -> Vec<(El, Attached<Box<dyn Fn()>>)> {
        self.dismissable
            .iter()
            .filter(|&&el| self.layout_rect(el).is_some())
            // A leaving overlay is no longer dismissed: it is going.
            .filter(|&&el| !self.path(el).iter().any(|&at| self.data(at).is_some_and(|data| data.inert)))
            .filter_map(|&el| self.data(el).and_then(|data| data.dismiss()).map(|dismiss| (el, dismiss)))
            .collect()
    }

    pub(crate) fn resolved_text(&self, el: El) -> ResolvedText {
        let mut chain = Vec::new();
        let mut current = Some(el);
        while let Some(id) = current {
            let Some(data) = self.data(id) else { break };
            chain.push(data.style.clone());
            current = self.parent(id);
        }
        let mut resolved = ResolvedText::default();
        for style in chain.into_iter().rev() {
            resolved = style.text.inherit(&resolved);
        }
        resolved
    }

    fn fit_of(&self, el: El) -> [bool; 2] {
        let Ok(params) = self.tree.params(&el) else { return [false; 2] };
        [content_sized(params, Axis::X), content_sized(params, Axis::Y)]
    }

    /// Recompute `el`'s layout parameters, and its children's while the
    /// change reaches them (an explicit worklist: no recursion).
    fn refresh_params(&mut self, el: El) {
        let mut pending = vec![el];
        while let Some(el) = pending.pop() {
            self.refresh_params_one(el, &mut pending);
        }
    }

    fn refresh_params_one(&mut self, el: El, pending: &mut Vec<El>) {
        let Some(data) = self.data(el) else { return };
        let parent = self.parent(el);
        let parent_style = parent.and_then(|parent| self.data(parent)).map(|parent| parent.style.clone());
        let parent_fit = parent.map_or([false; 2], |parent| self.fit_of(parent));
        let nowrap = if data.kind == NodeKind::Text { data.text_style().nowrap } else { false };
        let mut params = layout_params(&data.style, parent_style.as_deref(), &ParamsContext { kind: data.kind, viewport: self.viewport, hidden: *data.hidden, nowrap, parent_fit });
        // A scroll container sized by its content on an axis it scrolls
        // shrinks to the space it is given there, so its content scrolls
        // instead of growing it (no `min-h-0` needed, as CSS needs for a
        // scrolling flex item).
        if let Some(scroll) = data.scroll() {
            for (axis, scrolls) in [(Axis::X, scroll.x), (Axis::Y, scroll.y)] {
                if scrolls && params.size[axis] == Size::FitContent && params.max_size[axis].is_none() && !params.free_placement {
                    params.max_size[axis] = Some(Size::Fill);
                }
            }
        }
        if let Some((x, y)) = data.anchor_position() {
            params.free_placement = true;
            params.position = Xy::new(Pos::Pixels(x), Pos::Pixels(y));
            params.anchor = Xy::new(Anchor::Start, Anchor::Start);
            if params.size.x == Size::Fill {
                params.size.x = Size::FitContent;
            }
            if params.size.y == Size::Fill {
                params.size.y = Size::FitContent;
            }
        }
        // The tree keeps the params (with a hidden ancestor's `disabled`
        // merged in) and ignores an update that changes nothing.
        let Ok(&before) = self.tree.params(&el) else { return };
        let fit_before = self.fit_of(el);
        if self.tree.update_node_params(&el, params).is_err() {
            return;
        }
        if self.tree.params(&el).is_ok_and(|after| *after != before) {
            self.layout_dirty = true;
            // Children that stretch read whether this element fits its content.
            if self.fit_of(el) != fit_before {
                pending.extend(self.children(el));
            }
        }
    }

    /// Shape a text element's text with its inherited style. Unless
    /// `changed` (the text itself changed), an unchanged style keeps the
    /// shaped block.
    fn refresh_text(&mut self, el: El, changed: bool) {
        let resolved = self.resolved_text(el);
        let Some(data) = self.data(el) else { return };
        let format = TextFormat {
            size: resolved.size,
            weight: resolved.weight,
            italic: resolved.italic,
            tracking: resolved.tracking,
            line_height: resolved.line_height,
        };
        let unchanged = data.text_style() == resolved && data.block().is_some_and(|block| block.format == format);
        if unchanged && !changed {
            return;
        }
        let nowrap_changed = data.text_style().nowrap != resolved.nowrap;
        // The text is read in place: the tree and the text system are
        // separate fields.
        let Some(data) = self.tree.context(&el).ok().flatten() else { return };
        let block = match resolved.transform {
            Transform::None => self.text.layout(data.text(), format),
            transform => self.text.layout(&transform_text(data.text(), transform), format),
        };
        if let Some(data) = self.data_mut(el) {
            let part = data.text_part_mut();
            let change = part.block.set(Some(block)).and(part.text_style.set(resolved));
            self.note(el, change);
        }
        let _ = self.tree.mark_content_changed(&el);
        if nowrap_changed {
            self.refresh_params(el);
        }
        self.layout_dirty = true;
        self.paint_dirty = true;
    }

    fn refresh_text_subtree(&mut self, el: El) {
        let mut stack = vec![el];
        while let Some(id) = stack.pop() {
            let Some(data) = self.data(id) else { continue };
            let is_text = data.kind == NodeKind::Text;
            stack.extend(self.children(id));
            if is_text {
                self.refresh_text(id, false);
            }
        }
    }

    /// The interaction state of `el`. Reactive through its state signal.
    pub(crate) fn state_signal(&mut self, el: El) -> Option<RawSignal<u8>> {
        let data = self.data_mut(el)?;
        if data.state_signal().is_none() {
            let state = data.state;
            data.extra_mut().state_signal = Some(RawSignal::new(state));
        }
        data.state_signal()
    }

    pub(crate) fn set_state_bit(&mut self, el: El, bit: u8, on: bool) {
        let Some(data) = self.data_mut(el) else { return };
        let state = if on { data.state | bit } else { data.state & !bit };
        if state == data.state {
            return;
        }
        data.state = state;
        if let Some(signal) = data.state_signal() {
            signal.set(state);
        }
    }

    /// The nearest ancestor of `el` (or `el`) in group `name`.
    pub(crate) fn group_of(&self, el: El, name: &str) -> Option<El> {
        let mut current = Some(el);
        while let Some(id) = current {
            let data = self.data(id)?;
            if data.group() == Some(name) {
                return Some(id);
            }
            current = self.parent(id);
        }
        None
    }

    /// `el`'s layout rectangle, before scrolling.
    fn layout_rect(&self, el: El) -> Option<Bounds> {
        let rect = self.tree.layout(&el).ok()?;
        Some(Bounds::new(rect.x[0], rect.y[0], rect.x[1] - rect.x[0], rect.y[1] - rect.y[0]))
    }

    /// The scroll offset applied to `el`'s position by its ancestors.
    fn scroll_offset(&self, el: El) -> (f32, f32) {
        let mut offset = (0.0, 0.0);
        let mut current = self.parent(el);
        while let Some(id) = current {
            if let Some(scroll) = self.data(id).and_then(|data| data.scroll()) {
                offset.0 += scroll.offset.0;
                offset.1 += scroll.offset.1;
            }
            current = self.parent(id);
        }
        offset
    }

    /// Where `el` is drawn, in window coordinates.
    pub(crate) fn bounds(&self, el: El) -> Option<Bounds> {
        let rect = self.layout_rect(el)?;
        let (dx, dy) = self.scroll_offset(el);
        Some(Bounds::new(rect.x - dx, rect.y - dy, rect.width, rect.height))
    }

    /// Where a caret before byte `byte` of text element `el` sits: its
    /// window position and line height.
    pub(crate) fn text_caret(&self, el: El, byte: usize) -> Option<Bounds> {
        let data = self.data(el)?;
        let block = data.block()?;
        let bounds = self.bounds(el)?;
        let wrap = if data.text_style().nowrap { None } else { Some((bounds.width, self.scale)) };
        let (x, y) = block.caret(byte, wrap);
        Some(Bounds::new(bounds.x + x, bounds.y + y, 1.0, block.format.line_height))
    }

    /// The byte of text element `el` nearest the window point `(x, y)`.
    pub(crate) fn text_byte_at(&self, el: El, x: f32, y: f32) -> Option<usize> {
        let data = self.data(el)?;
        let block = data.block()?;
        let bounds = self.bounds(el)?;
        let wrap = if data.text_style().nowrap { None } else { Some((bounds.width, self.scale)) };
        Some(block.byte_at(x - bounds.x, y - bounds.y, wrap).min(data.text().len()))
    }

    /// The extent of `el`'s children, for scrolling.
    pub(crate) fn content_size(&self, el: El) -> (f32, f32) {
        let Some(own) = self.layout_rect(el) else { return (0.0, 0.0) };
        let Some(data) = self.data(el) else { return (0.0, 0.0) };
        let mut right = own.right();
        let mut bottom = own.bottom();
        for child in self.children(el) {
            if let Some(rect) = self.layout_rect(child) {
                right = right.max(rect.right() + data.style.padding[1]);
                bottom = bottom.max(rect.bottom() + data.style.padding[2]);
            }
        }
        (right - own.x, bottom - own.y)
    }

    /// A reactive accessor for `el`'s bounds, updated after every layout.
    pub(crate) fn bounds_signal(&mut self, el: El) -> Option<RawSignal<Bounds>> {
        let current = self.bounds(el).unwrap_or_default();
        let data = self.data_mut(el)?;
        if data.bounds_signal().is_none() {
            data.extra_mut().bounds_signal = Some(RawSignal::new(current));
            self.watched.push(el);
        }
        self.data(el)?.bounds_signal()
    }

    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        self.viewport = Xy::new(width, height);
        self.viewport_signal.set(self.viewport);
        // Screen lengths are the only parameters that read the window; the
        // solver re-evaluates whatever the new window size reaches.
        let screen_sized = self.screen_sized.clone();
        for el in screen_sized {
            self.refresh_params(el);
        }
        self.layout_dirty = true;
        // A resized canvas starts blank.
        self.invalidate_all();
    }

    /// Snap rectangle edges to a grid of `scale` device pixels per logical
    /// pixel (`None` for unsnapped), as a canvas at `devicePixelRatio` wants
    /// for crisp edges.
    pub(crate) fn set_pixel_scale(&mut self, scale: Option<f32>) {
        self.tree.set_pixel_scale(scale.and_then(craft_layout::PixelScale::new));
        self.scale = scale.filter(|scale| scale.is_finite() && *scale > 0.0).unwrap_or(1.0);
        self.layout_dirty = true;
        self.invalidate_all();
    }

    /// Rectangles moved (a layout or a scroll): extents need a new paint.
    pub(crate) fn geometry_changed(&mut self) {
        self.geometry_epoch += 1;
    }

    /// Lay out the graph, then place anchored overlays and lay out again
    /// while they move.
    pub(crate) fn solve(&mut self) {
        for _ in 0..4 {
            if !self.layout_dirty {
                break;
            }
            self.layout_dirty = false;
            self.paint_dirty = true;
            self.geometry_epoch += 1;
            let result = self.tree.solve_layout_with_measure(self.viewport, |_, node, wrap| {
                let (width, height) = node.and_then(|node| node.block()).map_or((0.0, 0.0), |block| block.measure(wrap));
                Xy::new(width, height)
            });
            if let Err(error) = result {
                crate::log::warn(alloc::format!("layout failed: {error:?}"));
            }
            self.place_anchored();
        }
        self.publish_bounds();
        // Content may have shrunk: keep every offset within its new limit.
        for el in self.scrolled.clone() {
            if let Some(scroll) = self.data(el).and_then(|data| data.scroll()) {
                self.scroll_to(el, scroll.offset);
            }
        }
        let scrolled: Vec<(RawSignal<(f32, f32)>, (f32, f32))> =
            self.scrolled.iter().filter_map(|&el| self.data(el).and_then(|data| data.scroll()).and_then(|scroll| scroll.setter.map(|set| (set, scroll.offset)))).collect();
        for (setter, offset) in scrolled {
            setter.set(offset);
        }
    }

    /// Publish the bounds that components read, one round of the frame's
    /// depth rule (`notify_rounds::deliver`, verified): a round after the
    /// first notifies only elements deeper than the shallowest the round
    /// before notified, so a frame's rounds are bounded by the tree depth.
    /// Changes left over wait for the next frame.
    pub(crate) fn publish_bounds(&mut self) {
        let mut entries: Vec<(RawSignal<Bounds>, Bounds)> = Vec::new();
        let mut depths: Vec<u32> = Vec::new();
        let mut changed: Vec<bool> = Vec::new();
        for &el in &self.watched {
            let (Some(signal), Some(bounds)) = (self.data(el).and_then(|data| data.bounds_signal()), self.bounds(el)) else { continue };
            let depth = self.path(el).len() as u32;
            changed.push(crate::reactive::untrack(|| signal.get()) != Some(bounds));
            depths.push(depth);
            entries.push((signal, bounds));
        }
        let (deliver, next) = crate::notify_rounds::deliver::<crate::memory::Heap>(&depths, &changed, self.notify_floor);
        let left = changed.iter().filter(|&&c| c).count() > deliver.len();
        if left && self.pending_frames == LOOP_FRAMES {
            crate::log::warn(alloc::format!("bounds changes kept feeding back into layout for {LOOP_FRAMES} frames; each frame delivers what its depth rule allows"));
        }
        self.notify_pending = left;
        if next.is_some() {
            self.notify_floor = next;
        }
        for index in deliver {
            let (signal, bounds) = entries[index];
            signal.set(bounds);
        }
    }

    fn place_anchored(&mut self) {
        let anchored: Vec<(El, AnchorSpec)> = self.anchored.iter().filter_map(|&el| self.data(el).and_then(|data| data.anchor()).map(|anchor| (el, anchor))).collect();
        for (el, spec) in anchored {
            let Some(own) = self.layout_rect(el) else { continue };
            let target = match (spec.point, spec.to) {
                (Some((x, y)), _) => Bounds::new(x, y, 0.0, 0.0),
                (None, Some(to)) => match self.bounds(to) {
                    Some(bounds) => bounds,
                    None => continue,
                },
                (None, None) => Bounds::new(0.0, 0.0, self.viewport.x, self.viewport.y),
            };
            let (w, h) = (own.width, own.height);
            let (vw, vh) = (self.viewport.x, self.viewport.y);
            let gap = spec.gap;
            let below = target.bottom() + gap;
            let above = target.y - gap - h;
            let (mut x, mut y) = match spec.placement {
                Placement::Bottom => (target.x + (target.width - w) / 2.0, below),
                Placement::BottomStart => (target.x, below),
                Placement::BottomEnd => (target.right() - w, below),
                Placement::Top => (target.x + (target.width - w) / 2.0, above),
                Placement::TopStart => (target.x, above),
                Placement::TopEnd => (target.right() - w, above),
                Placement::Left => (target.x - gap - w, target.y + (target.height - h) / 2.0),
                Placement::LeftStart => (target.x - gap - w, target.y),
                Placement::Right => (target.right() + gap, target.y + (target.height - h) / 2.0),
                Placement::RightStart => (target.right() + gap, target.y),
                Placement::Center => ((vw - w) / 2.0, (vh - h) / 2.0),
            };
            // Flip to the other side when there is no room, then clamp.
            let vertical = matches!(spec.placement, Placement::Bottom | Placement::BottomStart | Placement::BottomEnd | Placement::Top | Placement::TopStart | Placement::TopEnd);
            if vertical && y + h > vh && above >= 0.0 && y == below {
                y = above;
            } else if vertical && y < 0.0 && below + h <= vh {
                y = below;
            }
            x = x.clamp(0.0, (vw - w).max(0.0));
            y = y.clamp(0.0, (vh - h).max(0.0));
            let position = Some((crate::math::round(x), crate::math::round(y)));
            if self.data(el).is_some_and(|data| data.anchor_position() != position) {
                if let Some(data) = self.data_mut(el)
                    && let Some(extra) = data.extra_for(position.is_some())
                {
                    extra.anchor_position = position;
                }
                self.refresh_params(el);
            }
        }
    }

    fn visible(data: &Node) -> bool {
        !*data.hidden && data.style.display != Display::Hidden
    }

    /// Shown and there for the user: visible and not inert.
    fn exposed(data: &Node) -> bool {
        Self::visible(data) && !data.inert
    }

    /// The accessibility tree: every shown element with meaning, in tree
    /// order, under its nearest exposed ancestor (see `crate::a11y`).
    pub(crate) fn accessibility(&mut self) -> Vec<crate::a11y::A11yNode> {
        use crate::a11y::{A11yNode, Role};
        let mut out = Vec::new();
        // In reading order (`reading_children`): an overlay is read under
        // what it is anchored to.
        let anchored = self.anchored_overlays();
        // (element, nearest exposed ancestor, whether an ancestor names it)
        let mut stack = alloc::vec![(self.body, None::<u64>, false)];
        while let Some((el, parent, named_above)) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Self::exposed(data) {
                continue;
            }
            let semantics = data.extra().and_then(|extra| extra.semantics.as_deref());
            let hold = crate::reactive::Hold::new();
            let clickable = data.handlers().is_some_and(|handlers| !handlers.get(&hold).click.is_empty());
            let role = semantics.and_then(|s| s.role).or(if data.focusable && clickable {
                Some(Role::Button)
            } else if data.scroll().is_some() {
                Some(Role::ScrollRegion)
            } else if data.kind == NodeKind::Text && !named_above && !data.text().is_empty() {
                Some(Role::Text)
            } else if data.focusable {
                Some(Role::Group)
            } else {
                None
            });
            let mut next_parent = parent;
            let mut names_children = named_above;
            if let Some(role) = role
                && role != Role::Presentation
            {
                let name = match semantics.and_then(|s| s.label.as_ref()) {
                    Some(label) => label.as_str().to_string(),
                    None if data.kind == NodeKind::Text => data.text().to_string(),
                    None if role.named_by_content() || role == Role::ListItem => self.text_content(el),
                    None => String::new(),
                };
                if role.named_by_content() || role == Role::Text {
                    names_children = true;
                }
                let id = self.a11y_id(el);
                let Some(data) = self.data(el) else { continue };
                let semantics = data.extra().and_then(|extra| extra.semantics.as_deref());
                out.push(A11yNode {
                    id,
                    parent,
                    role,
                    name,
                    description: semantics.and_then(|s| s.description.as_ref()).map_or("", ElementText::as_str).to_string(),
                    bounds: self.bounds(el).unwrap_or_default(),
                    focusable: data.focusable,
                    skip_tab: data.skip_tab,
                    focused: self.focused == Some(el),
                    checked: semantics.and_then(|s| s.checked),
                    selected: semantics.and_then(|s| s.selected),
                    expanded: semantics.and_then(|s| s.expanded),
                    disabled: semantics.is_some_and(|s| s.disabled),
                    value: semantics.and_then(|s| s.value),
                    value_text: semantics.and_then(|s| s.value_text.as_ref()).map(|text| text.as_str().to_string()),
                    href: semantics.and_then(|s| s.href.as_ref()).map(|href| href.as_str().to_string()),
                });
                next_parent = Some(id);
            }
            for child in self.reading_children(el, &anchored).into_iter().rev() {
                stack.push((child, next_parent, names_children));
            }
        }
        out
    }

    /// A developer's view of `el` and its ancestors (deepest first): id,
    /// kind, resolved style, the layout parameters the engine got, bounds
    /// and extent, interaction state, queued frame flags, and what
    /// assistive technology sees. For `WebApp::inspect` and the harness.
    pub(crate) fn inspect(&self, el: El) -> String {
        let mut out = String::new();
        for (depth, id) in self.path(el).into_iter().enumerate() {
            let Some(data) = self.data(id) else { continue };
            let label = data.id().map(|id| alloc::format!("#{id}")).unwrap_or_default();
            out.push_str(&alloc::format!("{depth}: {:?} {label}\n", data.kind));
            if let Some(b) = self.bounds(id) {
                out.push_str(&alloc::format!("   bounds {:.1},{:.1} {:.1}x{:.1}\n", b.x, b.y, b.width, b.height));
            }
            let extent = data.extent.get();
            out.push_str(&alloc::format!("   extent ({},{})-({},{}) device px\n", extent.x0, extent.y0, extent.x1, extent.y1));
            if let Ok(params) = self.tree.params(&id) {
                out.push_str(&alloc::format!("   layout size {:?} min {:?} max {:?} children {:?}\n", params.size, params.min_size, params.max_size, params.children_layout));
            }
            let style = &*data.style;
            out.push_str(&alloc::format!(
                "   style display {:?} w {:?} h {:?} padding {:?} margin {:?} gap {:?} bg {:?} z {} clip {} opacity {}\n",
                style.display, style.width, style.height, style.padding, style.margin, style.gap, style.bg, style.z, style.clip, style.opacity
            ));
            let state = data.state;
            if state != 0 || data.queued != 0 {
                out.push_str(&alloc::format!("   state hover {} active {} focus {} focus-visible {}; queued flags {:#06b}\n",
                    state & HOVER != 0, state & ACTIVE != 0, state & FOCUS != 0, state & FOCUS_VISIBLE != 0, data.queued));
            }
            if let Some(role) = data.extra().and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.role) {
                out.push_str(&alloc::format!("   role {}\n", role.aria()));
            }
            if data.kind == NodeKind::Text {
                out.push_str(&alloc::format!("   text {:?}\n", data.text().to_string()));
            }
        }
        out
    }

    /// `el`'s accessibility id, handed out the first time it is exposed.
    fn a11y_id(&mut self, el: El) -> u64 {
        let next = self.next_a11y;
        let Some(data) = self.data_mut(el) else { return 0 };
        let extra = data.extra_mut();
        if extra.a11y_id != 0 {
            return extra.a11y_id;
        }
        extra.a11y_id = next;
        self.next_a11y += 1;
        self.a11y_ids.insert(next, el);
        next
    }

    /// The element an accessibility id names, if it still lives.
    pub(crate) fn from_a11y_id(&mut self, id: u64) -> Option<El> {
        let el = *self.a11y_ids.get(&id)?;
        if self.data(el).and_then(|data| data.extra()).is_some_and(|extra| extra.a11y_id == id) {
            Some(el)
        } else {
            self.a11y_ids.remove(&id);
            None
        }
    }

    /// `el`'s children in paint order: by z-index when any child has one.
    fn paint_order(tree: &LayoutTree<Node>, el: El, data: &Node, out: &mut Vec<El>) {
        out.clear();
        if let Ok(children) = tree.children(&el) {
            out.extend(children.map(NodeId::from));
        }
        if data.z_children > 0 {
            // By z, ties in tree order (`zorder::z_order`, verified).
            let z: Vec<i32> = out.iter().map(|child| tree.context(child).ok().flatten().map_or(0, |data| data.style.z)).collect();
            let children = core::mem::take(out);
            for index in crate::zorder::z_order::<crate::memory::Heap>(&z) {
                out.push(children[index]);
            }
        }
    }

    /// The deepest element under `(x, y)` that takes pointer events: the
    /// last, in paint order, whose bounds hold the device pixel there
    /// (`crate::hit`, verified; pruned by extents while they are current,
    /// which `hit::pruning_is_exact` shows finds the same element).
    pub(crate) fn hit(&self, x: f32, y: f32) -> Option<El> {
        let prune = self.extents_epoch == self.geometry_epoch;
        self.hit_with(x, y, prune)
    }

    fn hit_with(&self, x: f32, y: f32, prune: bool) -> Option<El> {
        let pixel = |v: f32| crate::space::clamp(crate::math::floor(v * self.scale) as i64);
        let mut search = HitSearch { graph: self, x: pixel(x), y: pixel(y), places: vec![(0, 0)], lists: Vec::new() };
        crate::hit::hit::<crate::memory::Heap, _>(&mut search, self.body, prune)
    }

    /// `el` and its ancestors, deepest first.
    pub(crate) fn path(&self, el: El) -> Vec<El> {
        let mut path = Vec::new();
        let mut current = Some(el);
        while let Some(id) = current {
            if self.data(id).is_none() {
                break;
            }
            path.push(id);
            current = self.parent(id);
        }
        path
    }

    /// Whether `ancestor` is `el` or contains it.
    pub(crate) fn contains(&self, ancestor: El, el: El) -> bool {
        self.path(el).contains(&ancestor)
    }

    /// The focusable elements in tree order.
    /// The overlays (children of the overlay layer) that are anchored to an
    /// element that exists, with that element.
    fn anchored_overlays(&self) -> Vec<(El, El)> {
        self.children(self.overlay)
            .into_iter()
            .filter_map(|root| Some((self.data(root)?.anchor()?.to.filter(|&to| self.data(to).is_some())?, root)))
            .collect()
    }

    /// The tree as it is read and tabbed through, from the body: each
    /// element's children, then the overlays anchored to it, so a menu sits
    /// right under what opened it. The overlay layer itself keeps only the
    /// overlays anchored to nothing (dialogs).
    fn reading_children(&self, el: El, anchored: &[(El, El)]) -> Vec<El> {
        if el == self.overlay {
            return self.children(el).into_iter().filter(|root| !anchored.iter().any(|(_, anchored)| anchored == root)).collect();
        }
        let mut children = self.children(el);
        children.extend(anchored.iter().filter(|(to, _)| *to == el).map(|&(_, root)| root));
        children
    }

    /// Whether `path` passes through an open focus scope.
    pub(crate) fn in_focus_scope(&self, path: &[El]) -> bool {
        self.modals.iter().any(|&(el, ..)| path.contains(&el))
    }

    /// `el` is going (removed or turned inert): focus inside an overlay
    /// goes back to what it is anchored to, and a focus scope gives focus
    /// back to what had it when it opened, if focus was inside it (or
    /// nowhere).
    fn release_focus(&mut self, el: El) {
        if let Some(back) = self.focus_return_for(el) {
            self.focus_return = Some(back);
        }
        if let Some(at) = self.modals.iter().position(|&(modal, ..)| modal == el) {
            let (_, opener, visible, _) = self.modals.remove(at);
            let inside = self.focused.is_none_or(|focused| self.path(focused).contains(&el));
            if inside && let Some(opener) = opener.filter(|&opener| self.data(opener).is_some() && !self.path(opener).contains(&el)) {
                self.focus_return = Some((opener, visible));
            }
            if self.modal_focus.is_some_and(|(modal, _)| modal == el) {
                self.modal_focus = None;
            }
        }
    }

    /// The newest open modal overlay.
    pub(crate) fn top_modal(&self) -> Option<El> {
        self.modals.iter().rev().filter(|&&(.., trap)| trap).map(|&(el, ..)| el).find(|&el| self.data(el).is_some())
    }

    pub(crate) fn focus_order(&self) -> Vec<El> {
        let anchored = self.anchored_overlays();
        let mut order = Vec::new();
        // Inside an open modal, Tab cycles through it alone, with the
        // overlays anchored inside it.
        let root = self.top_modal().unwrap_or(self.body);
        let mut stack = alloc::vec![root];
        while let Some(el) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Self::exposed(data) {
                continue;
            }
            if data.focusable && !data.skip_tab {
                order.push(el);
            }
            stack.extend(self.reading_children(el, &anchored).into_iter().rev());
        }
        order
    }

    /// Whether Enter (and, with `space`, Space) activates `el` as a click:
    /// buttons, checkboxes and switches; links on Enter only.
    pub(crate) fn activates(&self, el: El, space: bool) -> bool {
        use crate::a11y::Role;
        let role = self.data(el).and_then(|data| data.extra()).and_then(|extra| extra.semantics.as_deref()).and_then(|semantics| semantics.role);
        match role {
            Some(Role::Button | Role::Checkbox | Role::Switch | Role::Radio | Role::Tab | Role::MenuItem | Role::Option | Role::TreeItem) => true,
            Some(Role::Link) => !space,
            _ => false,
        }
    }

    /// Where focus goes when the scope `el` opens: its first Tab stop;
    /// else its selected focusable element (the chosen option); else its
    /// first focusable one.
    pub(crate) fn entry_focus(&self, el: El) -> Option<El> {
        let mut focusable = Vec::new();
        let mut stack = alloc::vec![el];
        while let Some(at) = stack.pop() {
            let Some(data) = self.data(at) else { continue };
            if !Self::exposed(data) {
                continue;
            }
            if data.focusable {
                if !data.skip_tab {
                    return Some(at);
                }
                focusable.push(at);
            }
            stack.extend(self.children(at).into_iter().rev());
        }
        let selected = |&at: &El| self.data(at).and_then(|data| data.extra()).and_then(|extra| extra.semantics.as_deref()).is_some_and(|s| s.selected == Some(true));
        focusable.iter().copied().find(selected).or_else(|| focusable.first().copied())
    }

    /// The first focusable element in `el`'s subtree.
    pub(crate) fn first_focusable(&self, el: El) -> Option<El> {
        let mut stack = alloc::vec![el];
        while let Some(at) = stack.pop() {
            let data = self.data(at)?;
            if !Self::exposed(data) {
                continue;
            }
            if data.focusable {
                return Some(at);
            }
            stack.extend(self.children(at).into_iter().rev());
        }
        None
    }

    /// If the focused element is inside `el`, which is going, and `el` is
    /// in an overlay anchored to an element: where focus goes back to.
    fn focus_return_for(&self, el: El) -> Option<(El, bool)> {
        let focused = self.focused?;
        let path = self.path(focused);
        if !path.contains(&el) {
            return None;
        }
        let root = *path.iter().find(|&&at| self.parent(at) == Some(self.overlay))?;
        let to = self.data(root)?.anchor()?.to?;
        let visible = self.data(focused).is_some_and(|data| data.state & FOCUS_VISIBLE != 0);
        Some((self.first_focusable(to).unwrap_or(to), visible))
    }

    /// The text shown by `el` and its descendants, for tests and lookups.
    pub(crate) fn text_content(&self, el: El) -> String {
        let mut out = String::new();
        let mut stack = vec![el];
        while let Some(id) = stack.pop() {
            let Some(data) = self.data(id) else { continue };
            if !Self::visible(data) {
                continue;
            }
            if data.kind == NodeKind::Text && !data.text().is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(data.text());
            }
            let mut children = self.children(id);
            children.reverse();
            stack.extend(children);
        }
        out
    }

    /// Every visible element, in tree order.
    pub(crate) fn all(&self) -> Vec<El> {
        let mut order = Vec::new();
        let mut stack = vec![self.body];
        while let Some(el) = stack.pop() {
            let Some(data) = self.data(el) else { continue };
            if !Self::visible(data) {
                continue;
            }
            order.push(el);
            let mut children = self.children(el);
            children.reverse();
            stack.extend(children);
        }
        order
    }

    /// A glyph outline in ems, for renderers.
    pub(crate) fn glyph_outline(&mut self, font: crate::text::FontKey, glyph: u32) -> Rc<[f32]> {
        self.text.outline(font, glyph)
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    /// After a paint, hit testing prunes subtrees by their recorded extents;
    /// it must find exactly what the full walk finds, scrolled or not.
    #[test]
    fn pruned_hits_match_the_full_walk() {
        let mut h = Harness::new(300.0, 400.0, |_| {
            v_flex()
                .p_2()
                .gap_2()
                .child(div().id("title").h_8().child("Rows"))
                .child(
                    v_flex()
                        .id("list")
                        .h_64()
                        .overflow_y_scroll()
                        .children((0..40).map(|i| div().id(format!("row{i}")).h_6().px_2().child(format!("Row {i}")).on_click(|_| {}))),
                )
                .into_view()
        });
        let check = |h: &mut Harness| {
            h.frame();
            crate::graph::with(|graph| {
                for y in (0..400).step_by(5) {
                    for x in (0..300).step_by(11) {
                        let (x, y) = (x as f32, y as f32);
                        assert_eq!(graph.hit(x, y), graph.hit_with(x, y, false), "at ({x}, {y})");
                    }
                }
            });
        };
        check(&mut h);
        h.scroll("#list", 90.0);
        check(&mut h);
    }

    /// User code that runs while the runtime holds a borrow (a destructor
    /// of a removed element's handler or of a disposed signal's value, a
    /// scheduler that flushes at once) can write signals and flush without
    /// a borrow failing.
    #[test]
    fn user_code_under_runtime_borrows_cannot_panic() {
        struct Noisy<'a>(&'a Signal<u32>);
        impl Drop for Noisy<'_> {
            fn drop(&mut self) {
                self.0.set_with(|n| n + 1);
                crate::reactive::flush();
            }
        }
        crate::reactive::set_scheduler(Some(alloc::boxed::Box::new(crate::reactive::flush)));
        let (_root, drops) = root(|cx| {
            let rows = cx.signal(alloc::vec![1u32, 2, 3]);
            let drops = cx.signal(0u32);
            let view = for_each(
                move || rows.get(),
                |row| *row,
                move |cx, row, _| {
                    let noisy = Noisy(drops);
                    // A signal holding a value with a destructor, disposed
                    // with the row.
                    let held = cx.signal_with(Noisy(drops), Equals::Never);
                    let _ = held;
                    div()
                        .h_4()
                        .child(text(move || format!("Row {}", row.get())))
                        .on_click(move |_| {
                            let _ = &noisy;
                        })
                        .into_view()
                },
            )
            .into_view();
            let mut h = Harness::mount(cx, 200.0, 200.0, view);
            h.frame();
            rows.set(alloc::vec![2]);
            h.frame();
            rows.set(alloc::vec![]);
            h.frame();
            drop(h);
            crate::reactive::set_scheduler(None);
            crate::reactive::flush();
            drops.get_untracked()
        });
        assert!(drops >= 2, "{drops}");
    }

    /// A very deep element tree costs heap, not native stack: mounting,
    /// layout, painting (full and incremental), hit testing, flushing and
    /// removal all run on a thread with a small stack.
    #[test]
    fn deep_trees_need_no_deep_stack() {
        let handle = std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(|| {
                let depth = 20_000;
                let (_root, count) = root(|cx| {
                    let shown = cx.signal(true);
                    let view = show(
                        move || shown.get(),
                        move |_| {
                            let mut node = div().w_4().h_4().bg(rgb(0x2563eb)).on_click(|_| {});
                            for _ in 0..depth {
                                node = div().child(node);
                            }
                            node.into_view()
                        },
                    )
                    .into_view();
                    let mut h = Harness::mount(cx, 300.0, 200.0, view);
                    let _ = h.paint();
                    let _ = h.frame();
                    assert!(crate::graph::with(|graph| graph.hit(2.0, 2.0)).flatten().is_some());
                    shown.set(false);
                    let _ = h.frame();
                    h.element_count()
                });
                count
            })
            .unwrap();
        assert!(handle.join().unwrap() < 10);
    }

    /// Dropping a window frees everything it made: no hold is left open,
    /// no husk waits, and no node or record of it stays in the runtime.
    #[test]
    fn a_dropped_window_frees_its_memory() {
        // The theme lives for the program; make it first.
        let _ = crate::theme::theme();
        crate::graph::uninstall();
        let before = crate::reactive::debug_counts();
        let h = Harness::new(300.0, 300.0, |cx| {
            let n = cx.signal(3i32);
            v_flex()
                .children((0..50).map(|i| div().id(format!("d{i}")).on_click(move |_| n.set(i)).child(text(move || alloc::format!("{}", n.get())))))
                .child(show(move || n.get() > 1, |_| div().child("shown").into_view()))
                .into_view()
        });
        drop(h);
        crate::graph::uninstall();
        let after = crate::reactive::debug_counts();
        assert_eq!(after, before, "(holds, husks, nodes) before and after");
    }

    /// `clamp_offset` lands in `[0, max]` for every float, keeping
    /// in-range offsets exactly.
    #[test]
    fn scroll_offsets_clamp_for_every_float() {
        let special = [0.0f32, -0.0, 1.0, -1.0, 0.5, 1e-45, -1e-45, 1e30, -1e30, f32::MAX, f32::MIN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, -f32::NAN, 120.0, 119.99];
        let mut values = special.to_vec();
        let mut state = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..1 << 20 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            values.push(f32::from_bits(state as u32));
        }
        for (i, &v) in values.iter().enumerate() {
            for &max in special.iter().chain(values[i % 4096..].iter().take(3)) {
                let out = crate::graph::clamp_offset(v, max);
                let top = if max.is_finite() && max > 0.0 { max } else { 0.0 };
                assert!(out.is_finite() && 0.0 <= out && out <= top, "clamp_offset({v:?}, {max:?}) = {out:?}");
                if 0.0 < v && v <= top {
                    assert_eq!(out.to_bits(), v.to_bits());
                }
            }
        }
    }

    /// Scroll offsets stay within what the content allows: a NaN wheel
    /// delta changes nothing, and shrinking content pulls the offset back.
    #[test]
    fn scroll_offsets_stay_within_the_content() {
        let (_root, ()) = root(|cx| {
        let rows = cx.signal(40usize);
        let view = v_flex()
            .id("list")
            .h_64()
            .overflow_y_scroll()
            .child(for_each(move || (0..rows.get()).collect::<alloc::vec::Vec<_>>(), |i| *i, |_, i, _| div().h_6().child(format!("Row {}", i.get())).into_view()))
            .into_view();
        let mut h = Harness::mount(cx, 300.0, 400.0, view);
        let state = |h: &mut Harness| {
            h.frame();
            crate::graph::with(|graph| {
                let el = graph.all().into_iter().find(|&el| graph.data(el).and_then(|data| data.id()) == Some("list")).unwrap();
                let scroll = graph.data(el).and_then(|data| data.scroll()).unwrap();
                (scroll.offset.1, scroll.max.1, crate::graph::frame::scroll_shift(graph.data(el).unwrap(), graph.scale).1)
            })
            .unwrap()
        };
        h.scroll("#list", 10_000.0);
        let (offset, max, shift) = state(&mut h);
        assert!(max > 0.0 && offset == max && shift as f32 == max.floor(), "{offset} {max} {shift}");
        h.scroll("#list", f32::NAN);
        assert_eq!(state(&mut h).0, offset);
        rows.set(12);
        let (offset, max, shift) = state(&mut h);
        assert!(offset <= max && offset == max && shift as f32 <= max, "after shrinking: {offset} {max} {shift}");
        rows.set(3);
        assert_eq!(state(&mut h), (0.0, 0.0, 0));
        });
    }

    /// At a fractional scale and fractional scroll offsets, the pruned and
    /// full searches still agree: both test device pixels against the
    /// rounded scroll shift painting uses. (Testing logical bounds against
    /// the exact offset, as hit testing once did, disagreed with pruning at
    /// 188 of these points.)
    #[test]
    fn pruned_hits_match_at_fractional_scroll_and_scale() {
        let mut h = Harness::new(300.0, 400.0, |_| {
            v_flex()
                .p_2()
                .gap_2()
                .child(div().id("title").h_8().child("Rows"))
                .child(
                    v_flex()
                        .id("list")
                        .h_64()
                        .overflow_y_scroll()
                        .children((0..40).map(|i| div().id(format!("row{i}")).h_6().px_2().child(format!("Row {i}")).on_click(|_| {}))),
                )
                .into_view()
        });
        crate::graph::with(|graph| graph.scale = 1.5);
        let mut bad = 0;
        for scroll in [0.4f32, 0.4, 0.3, 7.7, 0.2] {
            h.scroll("#list", scroll);
            h.frame();
            crate::graph::with(|graph| {
                for y in 0..4000 {
                    for x in [3.3f32, 50.0, 287.9] {
                        let y = y as f32 / 10.0;
                        if graph.hit(x, y) != graph.hit_with(x, y, false) {
                            bad += 1;
                        }
                    }
                }
            });
        }
        assert_eq!(bad, 0, "{bad} mismatches");
    }
}

/// `clamp_offset` for every pair of floats (Kani: `cargo kani --harness
/// clamp_offset_in_range` in `ui/`).
#[cfg(kani)]
mod kani_proofs {
    #[kani::proof]
    fn clamp_offset_in_range() {
        let (v, max): (f32, f32) = (kani::any(), kani::any());
        let out = super::clamp_offset(v, max);
        let top = if max.is_finite() && max > 0.0 { max } else { 0.0 };
        assert!(out.is_finite() && 0.0 <= out && out <= top);
        if 0.0 < v && v <= top {
            assert!(out.to_bits() == v.to_bits());
        }
        if !(v > 0.0) {
            assert!(out == 0.0);
        }
    }
}
