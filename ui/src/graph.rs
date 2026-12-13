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
use crate::style::{Display, NodeKind, ResolvedText, Rgba, Style, Transform};
use crate::text::{TextBlock, TextFormat, TextSystem};
use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::{Cell, RefCell};
use craft_layout::Xy;

mod compositor;
mod elements;
pub(crate) mod scene;
pub(crate) use elements::{ElView, Elements};
/// A layout pass's result: the rectangles that changed, and the rows
/// shifted together (`Elements::publish`).
pub(crate) type Laid = (Vec<(El, (Option<craft_layout::XyRect>, craft_layout::XyRect))>, Vec<(El, elements::Off)>);
mod frame;
mod focus;
mod a11y;
mod overlays;
mod inputs;
mod pool;
use crate::invalidation::class;
use crate::memory::RustVec;
use crate::style::attribute::{self, Cache, Inherit};
use inputs::Watched;
pub(crate) use inputs::Change;
pub use frame::{Frame, PixelMove};
pub use compositor::{Composite, LayerFrame, LayerTransform};

crate::local::ui_local! {
    static COMPOSITING: core::cell::Cell<bool> = core::cell::Cell::new(false);
    static CLIPS_CUT: core::cell::Cell<bool> = core::cell::Cell::new(false);
    static PIXEL_MOVES: core::cell::Cell<bool> = core::cell::Cell::new(pixel_moves_by_default());
    static FLASH_UPDATES: core::cell::Cell<bool> = core::cell::Cell::new(false);
    static UPDATES: core::cell::RefCell<Vec<Update>> = core::cell::RefCell::new(Vec::new());
    static LAST_UPDATES: core::cell::RefCell<Vec<Update>> = core::cell::RefCell::new(Vec::new());
}

/// What an update flash shows (`take_updates`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateKind {
    /// The element repainted: the rectangle is around what it repainted,
    /// its old ink and its new (a shadow, a focus ring past its bounds).
    Paint,
    /// Layout moved or resized the element, or it scrolled: the rectangle
    /// is its subtree's ink where it is now and where it was.
    Layout,
    /// The frame repainted the whole canvas (a theme, a resize, transforms
    /// coming or going): the rectangle is the canvas.
    Full,
    /// An element flashed lately is somewhere else now (a scroll, an
    /// ancestor moved): its flash follows it to the rectangle, or hides
    /// while the rectangle is empty (scrolled out, hidden, gone). Not a
    /// change of its own.
    Track,
}

/// One flash: a device-pixel rectangle of the canvas and what happened
/// there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    pub rect: crate::damage::IRect,
    pub kind: UpdateKind,
    /// The element it is of, a number unique to it (`Track` updates name
    /// it again); 0 for none (a full repaint, a removed element).
    pub el: u64,
}

/// Record, each frame, what changed on the canvas (`take_updates`): the
/// elements that repainted, those layout moved or resized, and frames that
/// repainted everything, for a host to flash them as a devtools
/// "highlight updates" mode does. This is the window-wide default; an
/// element's `rx::Element::flash_updates` turns them on or off for its
/// subtree, whatever this says. Off by default: with this off and no
/// element asking, nothing is recorded.
pub fn set_flash_updates(on: bool) {
    FLASH_UPDATES.with(|cell| cell.set(on));
    if !on {
        UPDATES.with(|u| u.borrow_mut().clear());
    }
}

/// Whether frames record their updates (`set_flash_updates`).
pub fn flash_updates() -> bool {
    FLASH_UPDATES.with(core::cell::Cell::get)
}

/// The updates recorded since the last call (`set_flash_updates`), in
/// device pixels of the canvas, frame by frame.
pub fn take_updates() -> Vec<Update> {
    UPDATES.with(|u| core::mem::take(&mut *u.borrow_mut()))
}

pub(crate) fn record_updates(updates: Vec<Update>) {
    UPDATES.with(|u| u.borrow_mut().extend(updates.iter().copied()));
    LAST_UPDATES.with(|u| *u.borrow_mut() = updates);
}

/// The updates the last frame recorded, left for `take_updates` (the
/// frame checker's flash premise, `frame::check_flashes`).
pub(crate) fn take_last_updates() -> Vec<Update> {
    LAST_UPDATES.with(|u| core::mem::take(&mut *u.borrow_mut()))
}

/// `CRAFT_PIXEL_MOVES` set (a std build): pixel moves on from the start, so
/// a test suite runs with them (its frame checks then check the moves).
fn pixel_moves_by_default() -> bool {
    #[cfg(feature = "std")]
    {
        std::env::var_os("CRAFT_PIXEL_MOVES").is_some()
    }
    #[cfg(not(feature = "std"))]
    {
        false
    }
}

/// Let frames move pixels (`Frame::moves`): rows that only moved by whole
/// device pixels over one solid color are copied on the canvas, not
/// repainted (`proofs/repaint.rs`, `moved_repaint_is_full_repaint`). For a
/// renderer that applies the moves before the passes and draws whole-pixel
/// shifts exactly (`craft_ui_gpu`); not the 2D canvas, whose wire
/// (`WebApp::frame`) carries no moves. Off by default, and while
/// compositing.
pub fn set_pixel_moves(on: bool) {
    PIXEL_MOVES.with(|cell| cell.set(on));
    with(|graph| {
        if graph.pixel_moves != on {
            graph.pixel_moves = on;
            graph.invalidate_all();
        }
    });
}

/// The renderer antialiases a shape its clip cuts differently from the
/// whole shape (Chromium's 2D canvas does; the GPU renderer clips exactly).
/// With compositing on, the compositor then keeps every clip it draws
/// through off the shapes: layer damage is widened as the canvas's is,
/// and a settled layer is replayed over whole widened rectangles instead
/// of split into its opaque interior and a rim (`compositor`).
pub fn set_clips_cut(on: bool) {
    CLIPS_CUT.with(|cell| cell.set(on));
    with(|graph| {
        if graph.clips_cut != on {
            graph.clips_cut = on;
            graph.invalidate_all();
        }
    });
}

/// Composite (`compositor`: scroll containers and fading elements as
/// layers), for a renderer that draws `Frame::layers` and keeps the canvas
/// in a texture of its own. Off by default: frames are flat. It holds for
/// the UI that runs now and those mounted after.
pub fn set_compositing(on: bool) {
    COMPOSITING.with(|cell| cell.set(on));
    with(|graph| {
        if graph.compositing != on {
            graph.compositing = on;
            graph.invalidate_all();
        }
    });
}
#[cfg(feature = "std")]
pub(crate) use frame::{FullPaint, check_composite, check_flashes, check_frame};
use crate::damage::IRect;
use crate::open_enum;

/// How many elements' state changes are listed between condition checks
/// before every element counts as changed (a hover moves a handful).
const STATE_CHANGES_LISTED: usize = 32;
/// Layout passes a frame's layout phase runs at most (anchored overlays
/// placed between them).
pub(crate) const LAYOUT_PASSES: usize = 4;

/// An element: a node of the layout graph. Copying one costs nothing.
pub use elements::El;

/// State bits (`crate::a11y::State`): what an element is in, for styles
/// (`.when(state, ..)`) and, for the semantic ones, assistive technology.
pub(crate) const HOVER: u32 = 1;
pub(crate) const ACTIVE: u32 = 2;
pub(crate) const FOCUS: u32 = 4;
/// Focus that came from the keyboard: it shows a focus ring.
pub(crate) const FOCUS_VISIBLE: u32 = 8;
/// Focus is on the element or a descendant (`:focus-within`).
pub(crate) const FOCUS_WITHIN: u32 = 16;
/// The rest of the kit's states, set with `Attr::State`.
pub(crate) const CHECKED: u32 = 1 << 5;
pub(crate) const SELECTED: u32 = 1 << 6;
pub(crate) const EXPANDED: u32 = 1 << 7;
pub(crate) const DISABLED: u32 = 1 << 8;
pub(crate) const INDETERMINATE: u32 = 1 << 9;
pub(crate) const OPEN: u32 = 1 << 10;
pub(crate) const INVALID: u32 = 1 << 11;
pub(crate) const PLACEHOLDER_SHOWN: u32 = 1 << 12;
pub(crate) const DRAGGING: u32 = 1 << 13;
/// The first bit apps' `Names<kind::State>`s get (`crate::condition`).
pub(crate) const FIRST_APP_STATE: u32 = 14;

pub(crate) use crate::held::{ElementText, Held};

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
    /// The path drawn right to left, for an icon that points along the line.
    pub mirrored: Option<&'static str>,
    pub stroke_width: f32,
    pub fill: bool,
}

/// Where an anchored overlay sits relative to its trigger.
#[open_enum]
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
    /// Centered on the trigger's outline toward its top-left: on a rounded
    /// trigger, on the corner's arc (`shape::Shape::boundary`), so a status
    /// dot sits on a circular avatar's edge whatever its size or radius.
    /// The gap moves it outward along that direction (inward when
    /// negative).
    OutlineTopLeft,
    /// `OutlineTopLeft` toward the top-right.
    OutlineTopRight,
    /// `OutlineTopLeft` toward the bottom-right.
    OutlineBottomRight,
    /// `OutlineTopLeft` toward the bottom-left.
    OutlineBottomLeft,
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
/// A token reader's static style: its refinement, the subtree theme it was
/// built under (`env::provide(env::Theme, ..)`), and its layout scope.
pub(crate) struct Themed {
    pub base: Rc<crate::style::StyleRefinement>,
    pub theme: Option<crate::theme::RxTheme>,
    pub layout: Option<crate::style::ScopeRules>,
}

/// An element's layout rules as an inherited attribute (`Rules`): its
/// resolved rules and everything its children resolve theirs from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RulesNode {
    rules: crate::style::LayoutDefaults,
    offers: bool,
    mode: crate::style::Inherit<crate::style::LayoutDefaults>,
    scope: Option<crate::style::ScopeRules>,
    find: Option<crate::style::LayoutDefaults>,
    /// The edit it makes to its children's rules (`layout_for_children`).
    for_children: crate::style::LayoutEdit,
}

impl RulesNode {
    /// What the root inherits: the window's rules, offered to no lookup,
    /// with no scope and no edit.
    fn above_root(window: crate::style::LayoutDefaults) -> Self {
        RulesNode {
            rules: window,
            offers: false,
            mode: crate::style::Inherit::DEFAULT,
            scope: None,
            find: None,
            for_children: crate::style::LayoutEdit::new(),
        }
    }
}

/// An attribute's cache: values by element.
impl<V: Copy> Cache<El, V> for hashbrown::HashMap<El, V> {
    fn get(&self, k: El) -> Option<V> {
        hashbrown::HashMap::get(self, &k).copied()
    }

    fn put(&mut self, k: El, v: V) {
        self.insert(k, v);
    }

    fn remove(&mut self, k: El) {
        hashbrown::HashMap::remove(self, &k);
    }
}

/// What a node states of its layout rules: the fields of its style its
/// rules resolve from (`rules_step`), and its kind.
#[derive(Clone, Copy)]
pub(crate) struct RulesOwn<'a> {
    style: RulesStyle<'a>,
    kind: NodeKind,
}

/// The fields of a style layout rules resolve from.
#[derive(Clone, Copy)]
struct RulesStyle<'a> {
    layout: &'a Option<crate::style::ScopeRules>,
    layout_edit: &'a crate::style::LayoutEdit,
    layout_for_children: &'a crate::style::LayoutEdit,
}

impl<'a> RulesOwn<'a> {
    fn of(style: &'a Style, kind: NodeKind) -> Self {
        RulesOwn { style: RulesStyle { layout: &style.layout, layout_edit: &style.layout_edit, layout_for_children: &style.layout_for_children }, kind }
    }
}

/// What an element states that the scene resolves it from
/// (`scene::Resolved`): its own style, its kind, the axes it scrolls on
/// and where it is anchored (`refresh_params`'s inputs of its own).
#[derive(Clone, Debug)]
pub(crate) struct Own {
    pub(crate) style: Arc<Style>,
    pub(crate) kind: NodeKind,
    pub(crate) scroll: [bool; 2],
    pub(crate) anchor: Option<(f32, f32)>,
    /// The window's size, for a style that reads it (screen lengths:
    /// `reads_viewport`); else none, so a resize leaves it alone.
    pub(crate) viewport: Option<Xy<f32>>,
}

impl PartialEq for Own {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.scroll == other.scroll && self.anchor == other.anchor && self.viewport == other.viewport
            && (Arc::ptr_eq(&self.style, &other.style) || *self.style == *other.style)
    }
}

impl Own {
    pub(crate) fn of(data: &Node, viewport: Xy<f32>) -> Self {
        let viewport = reads_viewport(&data.style).then_some(viewport);
        Own { style: (*data.style).clone(), kind: data.kind, scroll: data.scroll().map_or([false; 2], |s| [s.x, s.y]), anchor: data.anchor_position(), viewport }
    }

    pub(crate) fn rules(&self) -> RulesOwn<'_> {
        RulesOwn::of(&self.style, self.kind)
    }
}

/// One node's layout rules from its parent's (`Graph::resolve_rules`):
/// `window` the window's rules, `own` its style and kind (`None` for a
/// node that is not an element).
fn rules_step(window: crate::style::LayoutDefaults, own: Option<RulesOwn<'_>>, previous: &RulesNode) -> RulesNode {
    use crate::style::{Inherit, LayoutEdit, Lookup, Terminal};
    let terminal = |t: Terminal<crate::style::LayoutDefaults>| match t {
        Terminal::Root => window,
        Terminal::Value(rules) => rules,
    };
    let Some(RulesOwn { style, kind }) = own else {
        return RulesNode { rules: window, offers: true, mode: Inherit::DEFAULT, scope: None, find: None, for_children: LayoutEdit::new() };
    };
    let parent_edit = previous.for_children;
    // Its scope: the one it was built in; a text run is in its element's.
    let scope = style.layout.or_else(|| if kind == NodeKind::Text { previous.scope } else { None });
    let mode = style.layout_edit.inherit.or(parent_edit.inherit).unwrap_or(previous.mode);
    let offers = style.layout_edit.offers.or(parent_edit.offers).unwrap_or(true);
    // A scope entered between it and its parent is nearer than the parent.
    let entered = match (scope, previous.scope) {
        (Some(here), above) if above.map(|a| a.id) != Some(here.id) => Some(here.rules),
        _ => None,
    };
    let find = entered.or(if previous.offers { Some(previous.rules) } else { previous.find });
    let base = match mode {
        Inherit::From(t) => terminal(t),
        Inherit::Nearest(Lookup::Parent, or) => if previous.offers { previous.rules } else { terminal(or) },
        Inherit::Nearest(Lookup::Scope, or) => scope.map_or(terminal(or), |scope| scope.rules),
        Inherit::Nearest(Lookup::Offering, or) => find.unwrap_or(terminal(or)),
    };
    let rules = style.layout_edit.apply(parent_edit.apply(base));
    RulesNode { rules, offers, mode, scope, find, for_children: *style.layout_for_children }
}

/// Drop the cached values of `e`'s subtree, `e` included (the attribute's
/// cache contract; the scene resolves styles, so only a walk's cache uses
/// it).
#[allow(dead_code)]
fn forget_subtree<V, C: Cache<El, V>>(graph: &Graph, cache: &mut C, e: El) {
    let mut stack = alloc::vec![e];
    while let Some(at) = stack.pop() {
        cache.remove(at);
        stack.extend(graph.children(at));
    }
}

/// Layout rules (`style::LayoutDefaults`) as an inherited attribute
/// (`style::attribute`): each element's from its parent's record and its own
/// style (`Graph::resolve_rules`).
struct Rules<'g, 'w>(&'g Graph<'w>);

impl Inherit for Rules<'_, '_> {
    type Id = El;
    type Value = RulesNode;

    fn parent_of(&self, n: El) -> Option<El> {
        self.0.parent(n)
    }

    fn root_value(&self) -> RulesNode {
        RulesNode::above_root(self.0.layout_defaults)
    }

    fn step_of(&self, passed: RulesNode, n: El) -> RulesNode {
        self.0.resolve_rules(n, &passed)
    }

    fn same(&self, a: RulesNode, b: RulesNode) -> bool {
        a == b
    }

    fn forget_below<C: Cache<El, RulesNode>>(&self, cache: &mut C, e: El) {
        forget_subtree(self.0, cache, e);
    }
}

/// The inherited text style (`style::ResolvedText`) as an inherited
/// attribute: each element's text style over its parent's.
struct TextStyle<'g, 'w>(&'g Graph<'w>);

impl Inherit for TextStyle<'_, '_> {
    type Id = El;
    type Value = ResolvedText;

    fn parent_of(&self, n: El) -> Option<El> {
        self.0.parent(n)
    }

    fn root_value(&self) -> ResolvedText {
        ResolvedText::default()
    }

    /// An element's text style over what its parent passes down; a node
    /// that is not an element passes the default on.
    fn step_of(&self, passed: ResolvedText, n: El) -> ResolvedText {
        match self.0.data(n) {
            Some(data) => data.style.text.inherit(&passed),
            None => ResolvedText::default(),
        }
    }

    fn same(&self, a: ResolvedText, b: ResolvedText) -> bool {
        a == b
    }

    fn forget_below<C: Cache<El, ResolvedText>>(&self, cache: &mut C, e: El) {
        forget_subtree(self.0, cache, e);
    }
}

/// Hash-consed styles (`docs/history/FRAMEWORK.md` §8.4): equal styles share one `Rc`,
/// found by a fingerprint, so interning compares a new style only with the
/// few live styles that have the same fingerprint.
/// An element's style layers and what each sets (the inspector's).
pub(crate) type Layers = Rc<[(String, Vec<&'static str>)]>;

/// Layer lists in use, each once.
#[derive(Default)]
struct LayerLists { set: hashbrown::HashSet<Layers>, kept: usize }

impl LayerLists {
    fn intern(&mut self, layers: Vec<(String, Vec<&'static str>)>) -> Layers {
        if let Some(shared) = self.set.get(&layers[..]) { return shared.clone(); }
        // Grown to twice what was kept: lists no element holds go.
        if self.set.len() >= 2 * self.kept.max(64) {
            self.set.retain(|l| Rc::strong_count(l) > 1);
            self.kept = self.set.len();
        }
        let shared: Layers = layers.into();
        self.set.insert(shared.clone());
        shared
    }
}

#[derive(Default)]
struct Styles {
    table: hashbrown::HashMap<u64, Vec<alloc::sync::Weak<Style>>>,
    /// Interns since the last sweep of dead entries.
    since_sweep: usize,
    default: Option<Arc<Style>>,
}

impl Styles {
    /// Sweep dead entries every this many interns.
    const SWEEP: usize = 4096;

    fn intern(&mut self, style: Style) -> Arc<Style> {
        let print = fingerprint(&style);
        self.since_sweep += 1;
        if self.since_sweep >= Self::SWEEP {
            self.since_sweep = 0;
            self.table.retain(|_, bucket| {
                bucket.retain(|weak| weak.strong_count() > 0);
                !bucket.is_empty()
            });
        }
        let bucket = self.table.entry(print).or_default();
        bucket.retain(|weak| weak.strong_count() > 0);
        for weak in bucket.iter() {
            if let Some(shared) = weak.upgrade()
                && *shared == style
            {
                return shared;
            }
        }
        let shared = Arc::new(style);
        bucket.push(Arc::downgrade(&shared));
        shared
    }

    /// The default style, shared.
    fn default_style(&mut self) -> Arc<Style> {
        if let Some(shared) = &self.default {
            return shared.clone();
        }
        let shared = self.intern(Style::default());
        self.default = Some(shared.clone());
        shared
    }
}

/// A fingerprint of a style that equal styles share (numbers by value, with
/// both zeros alike; enums by variant; lists by length). It only narrows
/// the styles `Styles::intern` compares.
/// FxHash's mix, unseeded: the same words, the same hash.
struct Fx(u64);
impl core::hash::Hasher for Fx {
    #[inline]
    fn finish(&self) -> u64 { self.0 }
    #[inline]
    fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.write_u64(b as u64); } }
    #[inline]
    fn write_u8(&mut self, x: u8) { self.write_u64(x as u64) }
    #[inline]
    fn write_u16(&mut self, x: u16) { self.write_u64(x as u64) }
    #[inline]
    fn write_u32(&mut self, x: u32) { self.write_u64(x as u64) }
    #[inline]
    fn write_i32(&mut self, x: i32) { self.write_u64(x as u32 as u64) }
    #[inline]
    fn write_usize(&mut self, x: usize) { self.write_u64(x as u64) }
    #[inline]
    fn write_isize(&mut self, x: isize) { self.write_u64(x as u64) }
    #[inline]
    fn write_u64(&mut self, x: u64) { self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95); }
}

fn fingerprint(style: &Style) -> u64 {
    use core::hash::{Hash, Hasher};
    use core::mem::discriminant;
    // A fixed hash: a fingerprint is compared across calls (a default
    // builder is seeded afresh each time, and equal styles never met).
    let mut h = Fx(0);
    let num = |h: &mut dyn Hasher, x: f32| h.write_u32(if x == 0.0 { 0 } else { x.to_bits() });
    for x in style.padding.iter().chain(&style.gap).chain(&style.border).chain(&style.radius).chain(&style.outline) {
        num(&mut h, *x);
    }
    for x in [style.grow, style.corners, style.outline_offset, style.opacity, style.hit_slop] {
        num(&mut h, x);
    }
    h.write_i32(style.order);
    h.write_i32(style.z);
    h.write_u16(style.col_span);
    h.write_u8(style.concentric);
    let flags = [style.reverse, style.wrap, style.lanes, style.subgrid_rows, style.dashed, style.contour_spacing, style.outline_dashed,
        style.clip, style.cursor_pointer, style.pointer_events, style.visible == Some(false), style.visible == Some(true), style.bg.is_some(), style.transform.is_some(),
        style.sticky.is_some(), style.layout.is_some(), style.grid_areas.is_some(), style.outline_color.is_some()];
    h.write_u32(flags.iter().fold(0u32, |acc, &f| (acc << 1) | f as u32));
    h.write_usize(style.shadows.len());
    // Text and color: the fields that tell a template row's text spans and
    // their states apart (bold or not, one color or another), so a bucket
    // holds styles that are likely equal rather than every span's.
    let rgba = |h: &mut dyn Hasher, c: Option<crate::style::Rgba>| match c {
        Some(c) => for x in [c.r, c.g, c.b, c.a] { num(h, x) },
        None => h.write_u8(0xff),
    };
    let text = &style.text;
    for x in [text.size, text.tracking, text.stretch] { num(&mut h, x.unwrap_or(f32::INFINITY)); }
    h.write_u32(text.weight.map_or(u32::MAX, u32::from));
    h.write_u32(text.font.map_or(u32::MAX, u32::from));
    h.write_u8(text.italic.map_or(2, u8::from) | text.no_wrap.map_or(2, u8::from) << 2 | text.ellipsis.map_or(2, u8::from) << 4);
    rgba(&mut h, text.color);
    if let Some(crate::style::Background::Solid(c)) = &style.bg { rgba(&mut h, Some(*c)); }
    for c in style.border_color { rgba(&mut h, c); }
    rgba(&mut h, style.outline_color);
    discriminant(&style.display).hash(&mut h);
    discriminant(&style.direction).hash(&mut h);
    discriminant(&style.position).hash(&mut h);
    discriminant(&style.width).hash(&mut h);
    discriminant(&style.height).hash(&mut h);
    h.finish()
}

/// Frames in a row with bounds changes left over before that is reported
/// as a feedback loop.

/// An element's visual data: the context of its layout node.
pub(crate) struct Node {
    pub kind: NodeKind,
    pub state: u32,
    pub focusable: bool,
    /// Focusable, but Tab passes over it (a roving tab stop: arrows move
    /// focus within a group, which has one stop).
    pub skip_tab: bool,
    /// Shown but not there for the user: content leaving with an exit
    /// transition. Its subtree takes no pointer events, focus or reading.
    pub inert: bool,
    /// It is a composited effect layer's root (`compositor`): its segment
    /// and its subtree's are painted without its opacity, which the
    /// compositor applies.
    pub(crate) effect_root: bool,
    /// What the next frame needs for it (`frame::dirty` flags); on the
    /// dirty list when nonzero.
    queued: u8,
    /// What the scene resolved for it (`scene::Resolved`: its layout rules
    /// and parameters, its inherited text style, its content floor), as of
    /// the last pass: the scene's value, shared, not a copy. `None` until a
    /// pass resolves it. Written only by `Graph::take_resolved`, which
    /// names the classes a change reaches.
    resolved: Watched<Option<scene::Resolved>, { u32::MAX }>,
    /// Its segment was not built: it lies far outside what the frame shows
    /// (`docs/history/FRAMEWORK.md` §12, `frame::culled`); built when it comes near.
    pub(crate) stale: bool,
    /// Its children were not visited when it last was: they wait with it
    /// (`frame::waits_below`), unbuilt, and its next visit builds them.
    pub(crate) below_waits: bool,
    // Paint inputs (`inputs::Watched`): every write is noted.
    /// Whether the style sets any text property; painting passes the
    /// inherited text style through unchanged otherwise.
    sets_text: Watched<bool, { class::INHERITED }>,
    /// How many children have a nonzero z-index; painting sorts only then.
    /// Saturates and then stays at `u16::MAX`: painting then always sorts.
    z_children: u16,
    /// Its id: 4 bytes, so an element with only an id needs no `Extra`.
    id: Option<crate::name::Id>,
    /// Where its words came from (`rx::Text`): a message, data, or
    /// English written in place. A byte, so bound text needs no `Extra`.
    pub(crate) text_origin: Option<crate::rx::words::TextOrigin>,
    /// The frame that last recomputed its segment (frame numbers modulo
    /// 2^32: only compared for equality with the current frame).
    painted: u32,
    /// The frame in which it moved in paint order or scrolled: what it and
    /// its descendants show moved.
    moved: u32,
    /// Shared with every element styled the same way (`Styles`).
    pub style: Watched<Arc<Style>, { u32::MAX }>,
    /// Device pixels, in its content space, covering the element's bounds
    /// and the footprints of it and its descendants, as of the last frame
    /// (possibly larger; a clipping element's children stay within its
    /// bounds). Frames skip subtrees whose extent misses the damage; hit
    /// testing skips those whose extent misses the point.
    extent: Cell<IRect>,
    /// Device pixels, in its content space, covering the footprints of it
    /// and its descendants (a clipping element's bounds when a child
    /// draws), as of the last frame: its extent without the bounds. What
    /// moving, adding or removing it damages (`extent::draws_within`).
    ink: Cell<IRect>,
    /// The element's own paint operations, as of the last frame.
    segment: frame::Segment,
    /// Its corner less its parent's, in device pixels, when its segment,
    /// extent and ink were last stored: those are in its own frame (its
    /// corner, `frame::origin_px`), and this many device pixels from its
    /// parent's. A move by whole device pixels changes only this.
    /// Less its run's shift while its parent keeps an index of its
    /// children (`run`): `at()` is the sum.
    at: Cell<(i32, i32)>,
    /// The run of its parent's child index it is in (`frame::Run`), and
    /// where in it, last seen: rows slid together move by their run.
    /// Its children by extent (`Aux::index`). Boxed and made the first
    /// time either is set: few elements are a long list's rows or parents.
    aux: core::cell::OnceCell<alloc::boxed::Box<Aux>>,
    /// Text content, for text elements (its box reused, `pool`).
    text_part: pool::Pooled<TextPart>,
    /// Everything else an element may set, stored only once it sets any
    /// (its box reused, `pool`).
    extra: pool::Pooled<Extra>,
}

/// What only a long list's rows and their parents keep (`Node::aux`).
#[derive(Default)]
pub(crate) struct Aux {
    /// The run of its parent's child index it is in (`frame::Run`), and
    /// where in it, last seen: rows slid together move by their run.
    run: core::cell::RefCell<Option<Rc<frame::Run>>>,
    run_at: Cell<u32>,
    /// Its children by extent, for walks over many children: kept as
    /// children come, go, and change extent; rebuilt after their order
    /// changes.
    index: Cell<Option<Rc<frame::ChildIndex>>>,
}

/// A text element's content: its text, and the text shaped with its
/// inherited style.
#[derive(Default)]
pub(crate) struct TextPart {
    pub text: Watched<ElementText, { class::TEXT }>,
    /// Its inserted values and styled runs: boxed, since few texts have
    /// any (`None` when both are empty).
    rare: Option<Box<RareText>>,
    /// Shared with every element showing the same words the same way
    /// (`TextSystem::shared`).
    block: Watched<Option<alloc::sync::Arc<TextBlock>>, { class::TEXT }>,
    /// Which laying out of its text this is, unique to it: it changes
    /// whenever its size at some width may (its block or text style).
    generation: u64,
}

/// What few texts have (`TextPart::rare`).
#[derive(Default)]
struct RareText {
    /// Byte ranges of inserted values (a message's arguments) that bidi
    /// isolates (`strings::isolate`).
    isolates: Vec<(u32, u32)>,
    /// Its runs with styles of their own (`Text::spans`), colors resolved.
    spans: Vec<crate::text::TextSpan>,
}

impl TextPart {
    fn isolates(&self) -> &[(u32, u32)] { self.rare.as_ref().map_or(&[], |r| &r.isolates[..]) }
    fn spans(&self) -> &[crate::text::TextSpan] { self.rare.as_ref().map_or(&[], |r| &r.spans[..]) }

    /// Changes its rarer parts, unboxed again once both are empty.
    fn edit_rare(&mut self, edit: impl FnOnce(&mut RareText)) {
        edit(self.rare.get_or_insert_with(Default::default));
        if self.rare.as_ref().is_some_and(|r| r.isolates.is_empty() && r.spans.is_empty()) { self.rare = None; }
    }
}

pool::recycle!(TextPart, TEXT_PARTS);
pool::recycle!(Extra, EXTRAS);

/// The last text generation given out (`TextPart::generation`).
static TEXT_GENERATIONS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// What few elements set: handlers and identity, interaction signals,
/// scrolling, drawings and anchoring.
#[derive(Default)]
pub(crate) struct Extra {
    /// In the arena of the scope that mounted the element, which removes
    /// the element before freeing it.
    pub handlers: Option<Held<crate::events::Handlers<'static>>>,
    /// The element that opened the portal this one is the top of: where
    /// app events go on from it (`logical_path`).
    pub opened_by: Option<El>,
    pub group: Option<crate::name::NameId>,
    /// Its peer name: later siblings style themselves by its states.
    pub peer: Option<crate::name::NameId>,
    /// Its container name, for container conditions.
    pub container: Option<crate::name::NameId>,
    /// Whether `has` bits are kept for it, and their value.
    watches_has: bool,
    has: u32,
    /// The template row it is of, when its handlers are its site's: they
    /// run as that row's (`rx::InRow`).
    pub row: Option<crate::rx::TemplateRow>,
    /// A live region: text changing in it is announced.
    pub live: bool,
    /// Arrow keys move focus spatially inside it (`arrow_navigation`).
    pub arrows: bool,
    /// Its style's layers and what each sets (`Command::Layers`).
    layers: Option<Layers>,
    pub scroll: Watched<Option<Scroll>, { class::SCROLL_SETUP }>,
    pub canvas: Watched<Option<Rc<Vec<CanvasOp>>>, { class::CREATED }>,
    pub icon: Watched<Option<IconPaint>, { class::CREATED }>,
    /// The image it shows (`crate::image`) and the version painted.
    pub image: Watched<Option<(u32, u32)>, { class::CREATED }>,
    pub anchor: Option<AnchorSpec>,
    anchor_position: Option<(f32, f32)>,
    /// As `handlers`.
    pub dismiss: Option<Held<Box<dyn Fn()>>>,
    /// Declared accessibility semantics (`.role`, `.aria_label`).
    pub semantics: Option<Box<crate::a11y::Semantics>>,
    /// Its accessibility id, once the tree has exposed it (0 before).
    pub a11y_id: u64,
    /// The radii of its concentric corners (`Style::concentric`), physical
    /// corner order, as last resolved (`Graph::resolve_concentric`).
    pub concentric: [f32; 4],
    /// Its style is static but reads theme tokens: what resolves it again
    /// when the window's theme changes (`Graph::restyle_themed`).
    themed: Option<Box<Themed>>,
    /// Kept (`Graph::set_kept`): its own style, while it shows a hidden
    /// copy.
    kept: Option<Arc<Style>>,
    /// Whether its subtree's updates flash, where it says
    /// (`rx::Element::flash_updates`).
    flash_scope: Option<bool>,
    /// Its children in source order, where they use `order`: the layout
    /// tree holds them in layout order (`Graph::apply_order`).
    reading: Option<Vec<El>>,
    /// What it last said, as a live region (`Graph::announce_from`).
    live_said: Option<String>,
}

/// What the live elements use (`docs/history/STORAGE.md` §6): for each optional field
/// how many elements set it, and how many distinct values the shared parts
/// take. For measuring (`tests/census.rs`).
#[doc(hidden)]
pub fn __element_census() -> Option<String> {
    with(|graph| graph.element_census())
}

impl Graph<'_> {
    fn element_census(&self) -> String {
        use alloc::collections::{BTreeMap, BTreeSet};
        use alloc::format;
        let mut count: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut note = |field: &'static str, set: bool| if set { *count.entry(field).or_default() += 1 };
        let mut parts: BTreeMap<&'static str, BTreeSet<alloc::string::String>> = BTreeMap::new();
        let mut styles = BTreeSet::new();
        let mut kinds: BTreeMap<alloc::string::String, usize> = BTreeMap::new();
        let mut elements = 0usize;
        let mut stack = alloc::vec![self.body];
        while let Some(el) = stack.pop() {
            stack.extend(self.tree.children(el));
            let Some(node) = self.data(el) else { continue };
            elements += 1;
            *kinds.entry(format!("{:?}", node.kind)).or_default() += 1;
            styles.insert(Arc::as_ptr(&node.style) as usize);
            note("node.id", node.id.is_some());
            note("node.text_part", node.text_part.is_some());
            note("node.extra", node.extra.is_some());
            note("node.segment body", node.segment.has_body());
            note("node.segment local", node.segment.local().is_some());
            note("node.segment drawn", node.segment.drawn != IRect::default());
            note("node.child index", node.child_index().is_some());
            note("node.state", node.state != 0);
            note("node.focusable", node.focusable);
            note("node.skip_tab", node.skip_tab);
            note("node.inert", node.inert);
            note("node.effect_root", node.effect_root);
            note("node.rtl", node.rtl());
            note("node.stale", node.stale);
            note("node.below_waits", node.below_waits);
            note("node.z_children", node.z_children > 0);
            note("node.sets_text", *node.sets_text);
            if let Some(part) = node.text_part.get() {
                note("text.spans", !part.spans().is_empty());
                note("text.isolates", !part.isolates().is_empty());
                note("text.block", part.block.is_some());
            }
            if let Some(extra) = node.extra.get() {
                note("extra.handlers", extra.handlers.is_some());
                note("extra.opened_by", extra.opened_by.is_some());
                note("extra.group", extra.group.is_some());
                note("extra.peer", extra.peer.is_some());
                note("extra.container", extra.container.is_some());
                note("extra.watches_has", extra.watches_has);
                note("extra.has", extra.has != 0);
                note("extra.live", extra.live);
                note("extra.arrows", extra.arrows);
                note("extra.layers", extra.layers.is_some());
                note("extra.scroll", extra.scroll.is_some());
                note("extra.canvas", extra.canvas.is_some());
                note("extra.icon", extra.icon.is_some());
                note("extra.image", extra.image.is_some());
                note("extra.anchor", extra.anchor.is_some());
                note("extra.anchor_position", extra.anchor_position.is_some());
                note("extra.dismiss", extra.dismiss.is_some());
                note("extra.semantics", extra.semantics.is_some());
                note("extra.a11y_id", extra.a11y_id != 0);
                note("extra.concentric", extra.concentric != [0.0; 4]);
            }
            if let Some(params) = self.tree.params(el) {
                parts.entry("params (whole)").or_default().insert(format!("{params:?}"));
                parts.entry("params.rules").or_default().insert(format!("{:?}", params.rules));
                parts.entry("params.measure").or_default().insert(format!("{:?}", params.measure));
                parts.entry("params.layout").or_default().insert(format!("{:?}", params.layout));
                parts.entry("params.item").or_default().insert(format!("{:?}", params.item));
                parts.entry("params.node").or_default().insert(format!("{:?}", params.node));
            }
        }
        // How far each element is from the defaults (`docs/history/STORAGE.md`): its
        // style and params as leaves, compared one by one.
        let style_default = leaves(&format!("{:#?}", Style::default()));
        let params_default = leaves(&format!("{:#?}", craft_layout::LayoutParams::DEFAULT));
        let mut deviating: BTreeMap<alloc::string::String, usize> = BTreeMap::new();
        let (mut style_off, mut params_off) = (0usize, 0usize);
        let mut stack = alloc::vec![self.body];
        while let Some(el) = stack.pop() {
            stack.extend(self.tree.children(el));
            let Some(node) = self.data(el) else { continue };
            for (path, value) in leaves(&format!("{:#?}", &*node.style)) {
                if style_default.iter().find(|(p, _)| *p == path).is_none_or(|(_, v)| *v != value) {
                    style_off += 1;
                    *deviating.entry(format!("style.{path}")).or_default() += 1;
                }
            }
            if let Some(params) = self.tree.params(el) {
                for (path, value) in leaves(&format!("{params:#?}")) {
                    if params_default.iter().find(|(p, _)| *p == path).is_none_or(|(_, v)| *v != value) {
                        params_off += 1;
                        *deviating.entry(format!("params.{path}")).or_default() += 1;
                    }
                }
            }
        }
        let mut out = format!("{elements} elements\n");
        out += &format!("  leaves: style {}, params {}; off default per element: style {:.2}, params {:.2}\n",
            style_default.len(), params_default.len(), style_off as f64 / elements.max(1) as f64, params_off as f64 / elements.max(1) as f64);
        let mut paths: alloc::vec::Vec<_> = deviating.into_iter().collect();
        paths.sort_by(|a, b| b.1.cmp(&a.1));
        for (path, n) in paths.iter().take(24) {
            out += &format!("    off default {n:>7} ({:5.1}%) {path}\n", 100.0 * *n as f64 / elements.max(1) as f64);
        }
        out += &format!("  bytes: Node {}, Extra {}, TextPart {}, tree slot {}, LayoutParams {}\n",
            core::mem::size_of::<Node>(), core::mem::size_of::<Extra>(), core::mem::size_of::<TextPart>(),
            elements::SLOT_BYTES, core::mem::size_of::<craft_layout::LayoutParams>());
        out += &format!("  kinds: {kinds:?}\n");
        out += &format!("  caches: styles table {} buckets\n", self.styles.table.len());
        out += &format!("  distinct styles: {}\n", styles.len());
        for (part, values) in &parts {
            out += &format!("  distinct {part}: {}\n", values.len());
        }
        let mut fields: alloc::vec::Vec<_> = count.into_iter().collect();
        fields.sort_by(|a, b| b.1.cmp(&a.1));
        for (field, n) in fields {
            out += &format!("  {n:>7} ({:5.1}%) {field}\n", 100.0 * n as f64 / elements.max(1) as f64);
        }
        out
    }
}

/// A pretty `Debug` rendering as its leaves: each scalar's path of field
/// names and its text. For the census.
fn leaves(pretty: &str) -> alloc::vec::Vec<(alloc::string::String, alloc::string::String)> {
    use alloc::string::String;
    let mut path: alloc::vec::Vec<String> = alloc::vec::Vec::new();
    let mut out = alloc::vec::Vec::new();
    let mut index: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
    for line in pretty.lines() {
        let line = line.trim().trim_end_matches(',');
        if line.starts_with('}') || line.starts_with(']') || line.starts_with(')') {
            path.pop();
            index.pop();
            continue;
        }
        let (name, value) = match line.split_once(": ") {
            Some((name, value)) => (String::from(name), value),
            None => {
                // An item of a list or tuple: named by its position.
                let at = index.last_mut().map_or(0, |i| { *i += 1; *i - 1 });
                (alloc::format!("{at}"), line)
            }
        };
        if value.ends_with('{') || value.ends_with('[') || value.ends_with('(') {
            path.push(name);
            index.push(0);
        } else if !line.is_empty() && path.len() > 0 || !line.ends_with('{') {
            let mut full = path.iter().skip(1).cloned().collect::<alloc::vec::Vec<_>>();
            full.push(name);
            out.push((full.join("."), String::from(value)));
        }
    }
    out
}

/// One fewer z-indexed child, unless the count saturated (it no longer
/// knows how many there are).
fn z_less(count: u16) -> u16 {
    if count == u16::MAX { count } else { count.saturating_sub(1) }
}

impl Node {
    /// Its extent in its parent's frame (`at` on from its own).
    #[inline]
    pub(crate) fn extent_in(&self) -> IRect {
        frame::moved_rect(self.extent.get(), self.at())
    }

    /// Its ink in its parent's frame.
    #[inline]
    pub(crate) fn ink_in(&self) -> IRect {
        frame::moved_rect(self.ink.get(), self.at())
    }

    /// Its corner less its parent's, in device pixels, as paint last
    /// placed it (`at`, and its run's shift).
    #[inline]
    pub(crate) fn at(&self) -> (i32, i32) {
        let own = self.at.get();
        match self.shift() {
            Some(by) => (own.0 + by.0, own.1 + by.1),
            None => own,
        }
    }

    /// Its run's shift, if it is in a run.
    #[inline]
    fn shift(&self) -> Option<(i32, i32)> {
        self.aux.get()?.run.borrow().as_ref().map(|run| run.shift.get())
    }

    /// The run of its parent's child index it is in, last seen.
    pub(crate) fn run(&self) -> Option<Rc<frame::Run>> {
        self.aux.get()?.run.borrow().clone()
    }

    pub(crate) fn set_run(&self, run: Option<Rc<frame::Run>>) {
        if run.is_none() && self.aux.get().is_none() { return; }
        *self.aux.get_or_init(Default::default).run.borrow_mut() = run;
    }

    /// Where in its run it is, last seen.
    pub(crate) fn run_at(&self) -> u32 {
        self.aux.get().map_or(0, |aux| aux.run_at.get())
    }

    pub(crate) fn set_run_at(&self, at: u32) {
        if at == 0 && self.aux.get().is_none() { return; }
        self.aux.get_or_init(Default::default).run_at.set(at);
    }

    /// Its children by extent, if kept.
    pub(crate) fn child_index(&self) -> Option<Rc<frame::ChildIndex>> {
        let aux = self.aux.get()?;
        let index = aux.index.take();
        aux.index.set(index.clone());
        index
    }

    pub(crate) fn set_child_index(&self, index: Option<Rc<frame::ChildIndex>>) {
        if index.is_none() && self.aux.get().is_none() { return; }
        self.aux.get_or_init(Default::default).index.set(index);
    }

    /// Sets `at()`.
    #[inline]
    pub(crate) fn set_at(&self, at: (i32, i32)) {
        let by = self.shift().unwrap_or((0, 0));
        self.at.set((at.0 - by.0, at.1 - by.1));
    }

    /// `at()` less its run's shift.
    #[inline]
    pub(crate) fn own_at(&self) -> (i32, i32) {
        self.at.get()
    }

    #[inline]
    pub(crate) fn extra(&self) -> Option<&Extra> {
        self.extra.get()
    }

    /// The element's `Extra`, made when it first sets anything in it.
    #[inline]
    pub(crate) fn extra_mut(&mut self) -> &mut Extra {
        self.extra.get_or_default()
    }

    /// The element's `Extra` for a write that sets something (`set`), made
    /// if needed; for a write that clears, the one it has, if any.
    #[inline]
    fn extra_for(&mut self, set: bool) -> Option<&mut Extra> {
        if set { Some(self.extra_mut()) } else { self.extra.get_mut() }
    }

    #[inline]
    fn text_part_mut(&mut self) -> &mut TextPart {
        self.text_part.get_or_default()
    }

    /// The element's text ("" without any).
    #[inline]
    pub(crate) fn text(&self) -> &str {
        self.text_part.get().map_or("", |part| part.text.as_str())
    }

    /// The text's runs with styles of their own (none for a plain text).
    #[inline]
    pub(crate) fn text_spans(&self) -> &[crate::text::TextSpan] {
        self.text_part.get().map_or(&[], TextPart::spans)
    }

    #[inline]
    /// Its text's generation (`TextPart::generation`; 0 without a text).
    pub(crate) fn text_generation(&self) -> u64 {
        self.text_part.get().map_or(0, |part| part.generation)
    }

    /// Its text's block, shared: what a measure on another thread reads.
    pub(crate) fn shared_block(&self) -> Option<alloc::sync::Arc<TextBlock>> {
        self.text_part.get().and_then(|part| (*part.block).clone())
    }

    pub(crate) fn block(&self) -> Option<&TextBlock> {
        self.text_part.get().and_then(|part| part.block.as_deref())
    }

    /// Its text's size, wrapped at `wrap` or on one line: what layout
    /// measures it by.
    pub(crate) fn text_size(&self, wrap: Option<craft_layout::Lu>) -> Xy<craft_layout::Lu> {
        text_size_of(self.block(), self.text_style(), wrap, false)
    }

    /// [`text_size`](Self::text_size) at `wrap`, and the least wider wrap
    /// at which it is other (`None`: none): one breaking, where a size
    /// alone would take a search for that width. `None` for a text whose
    /// size follows its room otherwise (`text_fit`).
    pub(crate) fn text_size_next(&self, wrap: craft_layout::Lu) -> Option<(Xy<craft_layout::Lu>, Option<craft_layout::Lu>)> {
        use craft_layout::Lu;
        let Some(block) = self.block() else { return Some((self.text_size(Some(wrap)), None)) };
        if self.text_style().fit { return None; }
        let size = self.text_size(Some(wrap));
        let next = block.next_break(crate::math::px(wrap)).map(|needed| {
            // The least wrap whose limit (as `TextBlock::lines` adds its
            // slack, in f32) holds the width needed.
            let holds = |u: i64| needed <= crate::math::px(Lu::from_units(u)) + 0.01;
            let mut u = crate::math::lu(needed - 0.01).units().max(wrap.units() + 1);
            while !holds(u) { u += 1; }
            while u - 1 > wrap.units() && holds(u - 1) { u -= 1; }
            Lu::from_units(u)
        });
        Some((size, next))
    }

    /// Its text's min-content width: a line that does not wrap stays
    /// whole, and wrapping text keeps its longest word (CSS's min-content).
    pub(crate) fn text_min_width(&self) -> craft_layout::Lu {
        text_min_width_of(self.block(), self.text_style(), false)
    }

    #[inline]
    /// Its inherited text style, as the scene resolved it.
    pub(crate) fn text_style(&self) -> ResolvedText {
        self.resolved.as_ref().map_or_else(ResolvedText::default, |r| r.text)
    }

    /// Whether it lays out right to left (its layout rules' `Dir`): it is
    /// drawn and hit with its sides traded (`frame::sided`).
    #[inline]
    pub(crate) fn rtl(&self) -> bool {
        self.resolved.as_ref().is_some_and(|r| r.layout_rules().dir == crate::style::Dir::Rtl)
    }

    /// How its min-content treats words, for its text's min-content width
    /// and its children's floor (from its layout parameters).
    pub(crate) fn floor(&self) -> crate::style::ContentFloor {
        self.resolved.as_ref().map_or(crate::style::ContentFloor::None, |r| r.floor)
    }

    /// Its layout parameters, as the scene resolved them.
    #[inline]
    pub(crate) fn params(&self) -> Option<&craft_layout::LayoutParams> {
        self.resolved.as_ref().map(|r| &*r.params)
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
    pub(crate) fn image(&self) -> Option<u32> {
        self.extra().and_then(|extra| *extra.image).map(|(id, _)| id)
    }

    pub(crate) fn icon(&self) -> Option<IconPaint> {
        self.extra().and_then(|extra| *extra.icon)
    }

    #[inline]
    pub(crate) fn id(&self) -> Option<crate::name::Id> {
        self.id
    }

    #[inline]
    pub(crate) fn group(&self) -> Option<crate::name::NameId> {
        self.extra().and_then(|extra| extra.group)
    }

    #[inline]
    pub(crate) fn handlers(&self) -> Option<Held<crate::events::Handlers<'static>>> {
        self.extra().and_then(|extra| extra.handlers.clone())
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
    pub(crate) fn dismiss(&self) -> Option<Held<Box<dyn Fn()>>> {
        self.extra().and_then(|extra| extra.dismiss.clone())
    }

    #[inline]
    pub(crate) fn peer(&self) -> Option<crate::name::NameId> {
        self.extra().and_then(|extra| extra.peer)
    }

    #[inline]
    pub(crate) fn container(&self) -> Option<crate::name::NameId> {
        self.extra().and_then(|extra| extra.container)
    }
}

impl Node {
    fn new(kind: NodeKind, style: Arc<Style>) -> Self {
        Self {
            kind,
            state: 0,
            focusable: false,
            skip_tab: false,
            effect_root: false,
            inert: false,
            queued: 0,
            resolved: Watched::new(None),
            stale: false,
            below_waits: false,
            sets_text: Watched::new(false),
            z_children: 0,
            id: None,
            text_origin: None,
            painted: 0,
            moved: 0,
            style: Watched::new(style),
            extent: Cell::new(IRect::default()),
            ink: Cell::new(IRect::default()),
            segment: frame::Segment::default(),
            at: Cell::new((0, 0)),
            aux: core::cell::OnceCell::new(),
            text_part: pool::Pooled::none(),
            extra: pool::Pooled::none(),
        }
    }
}

/// The window as the frame's stages see it: its state, and the element
/// columns lent beside it (`ui/docs/design/OWNERSHIP.md` §4: the columns are their
/// owner's, `COLUMNS`, not the window's). Reads of window state go through
/// to `WindowState`.
pub(crate) struct Graph<'a> {
    win: &'a mut WindowState,
    tree: &'a mut Elements,
}

impl core::ops::Deref for Graph<'_> {
    type Target = WindowState;
    #[inline]
    fn deref(&self) -> &WindowState { self.win }
}

impl core::ops::DerefMut for Graph<'_> {
    #[inline]
    fn deref_mut(&mut self) -> &mut WindowState { self.win }
}

/// What a window keeps besides its element columns: pointer, focus,
/// overlays, text system, damage, frame bookkeeping.
pub(crate) struct WindowState {
    /// The elements holding sticky (`Style::sticky`): where they show
    /// follows their scroller's offset and the layout.
    sticky: Vec<El>,
    /// Elements with concentric corners (`Style::concentric`); stale
    /// entries are dropped as they are found.
    concentric: Vec<El>,
    /// How many elements keep `has` bits: state changes walk their
    /// ancestors only while there are some.
    has_watchers: usize,
    pub(crate) text: TextSystem,
    pub body: El,
    pub overlay: El,
    pub viewport: Xy<f32>,
    pub layout_dirty: bool,
    /// Exposed elements by accessibility id, and the next id to hand out.
    pub(crate) a11y_ids: alloc::collections::BTreeMap<u64, El>,
    pub(crate) next_a11y: u64,
    pub paint_dirty: bool,
    pub background: Rgba,
    // Registries, so a frame or a click never scans the whole graph.
    scrolled: Vec<El>,
    /// An element focused from the keyboard or the program, to scroll into
    /// view after the next layout (`reveal_pending`).
    /// What waits for the next layout, in the order asked
    /// (`pipeline`, the post-layout phase).
    after_layout: Vec<AfterLayout>,
    /// Offsets the app asked for (`Command::ScrollTo`), applied after the
    /// next layout.

    /// The elements showing each image, to repaint when it updates.
    image_users: hashbrown::HashMap<u32, Vec<El>>,
    /// The layout rules in effect (`style::LayoutDefaults`).
    pub(crate) layout_defaults: crate::style::LayoutDefaults,
    /// Elements by id (indexed by the id's dense index), for lookups and
    /// the duplicate check.
    ids: Vec<Option<El>>,
    /// Recently stored styles: elements styled alike share one.
    styles: Styles,
    /// The inspector's layer lists, shared: elements built alike list
    /// the same layers (one list, not one each, to make and to free).
    layer_lists: LayerLists,
    /// Elements whose segments were not built, far outside the frame
    /// (`Node::stale`), and the geometry they were last checked against.
    /// With each: how far outside the demand it was (device pixels) and the
    /// scroll travel then; it cannot come near before travelling that far.
    /// Soonest due first (`frame::Stale`): a frame checks only those the
    /// travel since reached, not every one waiting.
    pub(crate) stale: frame::Stale,
    pub(crate) stale_epoch: u64,
    /// Device pixels scrolled in all, by any container (and a jump when the
    /// viewport changes): what bounds how far a waiting element moved.
    pub(crate) scroll_travel: i64,
    /// Counts scroll offset and viewport changes: what moves waiting
    /// elements toward the screen without moving them in layout (a layout
    /// that moves one recomputes it, which checks it again).
    pub(crate) scroll_epoch: u64,
    /// Layout passes run: what a text's layout (a caret's place) moves with
    /// even where no bounds change.
    pub(crate) passes: u64,
    /// `frame::demand` for the frame being painted.
    pub(crate) demand_rect: crate::damage::IRect,
    /// The token readers (`docs/history/FRAMEWORK.md` §8.3): elements whose style is
    /// static but reads theme tokens, each with what resolves it again
    /// when the window's theme changes in its record (`Extra::themed`),
    /// listed here for `restyle_themed`; those gone are dropped as they
    /// are found. Elements with reactive styles or conditions follow the
    /// theme in their own rule instead.
    themed: Vec<El>,
    /// The theme the token readers were last resolved with.
    themed_with: Option<Rc<crate::theme::Theme>>,
    /// A subtree's theme changed (`env::provide_rule(env::Theme, ..)`):
    /// the token readers resolve again though the window's has not.
    themed_stale: bool,
    /// Counts layouts and scrolls; the paint that recorded the extents saw
    /// `extents_epoch`.
    geometry_epoch: u64,
    /// `geometry_epoch` as `solve_end` last read the geometry.
    settled_epoch: u64,
    /// Bumped whenever an element's state bits change: conditions on state
    /// need checking again only then (or after a layout).
    state_epoch: u64,
    /// The elements whose state bits changed since `sync_bounds` last
    /// looked (`take_state_changes`); `None` once too many to list.
    state_changes: Option<Vec<El>>,
    extents_epoch: u64,
    /// Elements the next frame updates; their `queued` flags say how.
    dirty: Vec<El>,
    /// What the next frame repaints, in device pixels.
    damage: Vec<IRect>,
    /// Damage from segment diffs, which unchanged opaque fills painted later
    /// can cover.
    candidates: Vec<frame::Candidate>,
    /// With update flashes on: the elements layout moved or resized this
    /// frame (`take_moved`), for `paint_frame` to record.
    flash_layout: Vec<El>,
    /// Elements whose paint changed this frame, while flashes are on,
    /// each with what it damaged on the canvas (its old and new ink where
    /// they differ; empty when not known, in a layer's space).
    flash_paint: Vec<(El, IRect)>,
    /// Where elements removed since the last frame showed, while flashes
    /// are on.
    flash_removed: Vec<IRect>,
    /// What damage of an element's whole showing (`damage_shown`: where it
    /// was, as it moves or hides) took on the canvas, while flashes are on.
    flash_shown: Vec<(El, IRect)>,
    /// Elements flashed lately, where each showed at the last frame and
    /// for how many more frames it is followed (`UpdateKind::Track`).
    flash_tracked: alloc::collections::BTreeMap<El, (IRect, u16)>,
    /// Elements that set update flashes for their subtree
    /// (`rx::Element::flash_updates`, `Extra::flash_scope`): the nearest
    /// one up the tree decides, and with none, `set_flash_updates` does.
    /// Those gone are dropped as they are found.
    flash_scopes: Vec<El>,
    /// Frames painted.
    frame: u64,
    /// The next frame repaints everything.
    full_repaint: bool,
    /// Device pixels per logical pixel.
    pub(crate) scale: f32,
    /// Whether paint's frames were the elements' corners when it last
    /// painted (`frame::framed`).
    pub(crate) framed: bool,
    /// What ancestors pass down, while `take_moved` damages many elements.
    pub(crate) damage_memo: Option<frame::ContextMemo>,
    painted_theme: Option<Rc<crate::theme::Theme>>,
    /// The renderer composites layers (`compositor`): scroll containers
    /// paint their children into layers of their own.
    pub(crate) compositing: bool,
    /// The renderer's clips cut shapes inexactly (`set_clips_cut`).
    pub(crate) clips_cut: bool,
    /// Frames may move pixels (`set_pixel_moves`).
    pub(crate) pixel_moves: bool,
    /// This frame's pixel moves so far (`Graph::move_run`).
    pub(crate) moves: Vec<frame::PixelMove>,
    /// The compositor's layers and what it keeps between frames.
    compositor: compositor::Compositor,
    /// Where the pointer is and what it holds: hovered and pressed paths, its position, a drag.
    pub(crate) pointer: Pointer,
    /// Focus: the focused element, where focus returns when an overlay closes, the open modals and focus scopes.
    pub(crate) focus: Focus,
    /// Overlays: anchored elements, what a press outside or Escape dismisses, elements sized to the window.
    pub(crate) overlays: Overlays,
    /// Assistive technology: reading order around overlays, live regions and what they said.
    pub(crate) a11y: A11y,
    /// Developer tools: where elements were built, and the work counted for `Harness::work`.
    pub(crate) tools: Tools,
    /// The pixel grid rectangles snap to (`set_pixel_scale`).
    pub(crate) pixel_scale: Option<craft_layout::PixelScale>,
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
struct HitSearch<'a, 'w> {
    graph: &'a Graph<'w>,
    x: i32,
    y: i32,
    /// The shift and the rotations around the element being searched. Under
    /// a rotation the shift is where it began, and later scroll offsets are
    /// in the map (as `frame::Place` keeps them).
    places: Vec<((i32, i32), Option<frame::Mat>)>,
    /// The corner of each place's frame (`frame::origin_px` of the element
    /// entered), beside `places`.
    origins: Vec<(i32, i32)>,
    lists: Vec<Vec<El>>,
}

impl HitSearch<'_, '_> {
    /// Whether `r`, in content space at `place`, holds the pixel: under a
    /// rotation, the pixel's center mapped back into content space.
    fn holds_at(&self, r: &IRect, ((dx, dy), matrix): ((i32, i32), Option<frame::Mat>)) -> bool {
        match matrix {
            None => crate::space::holds(r, dx, dy, self.x, self.y),
            Some(m) => {
                let (x, y) = m.inverse().apply((self.x - dx) as f32 + 0.5, (self.y - dy) as f32 + 0.5);
                (r.x0 as f32) <= x && x < r.x1 as f32 && (r.y0 as f32) <= y && y < r.y1 as f32
            }
        }
    }

    /// The pixel's center in content space at `place` (mapped back through
    /// the rotations, as `holds_at` maps it).
    fn center_at(&self, ((dx, dy), matrix): ((i32, i32), Option<frame::Mat>)) -> (f32, f32) {
        let (x, y) = ((self.x - dx) as f32 + 0.5, (self.y - dy) as f32 + 0.5);
        match matrix {
            None => (x, y),
            Some(m) => m.inverse().apply(x, y),
        }
    }

    /// The corner of the frame the element being searched is in.
    fn origin(&self) -> (i32, i32) {
        self.origins.last().copied().unwrap_or((0, 0))
    }

    fn place(&self) -> ((i32, i32), Option<frame::Mat>) {
        self.places.last().copied().unwrap_or(((0, 0), None))
    }

    /// The place of `el` itself: its own rotation added.
    fn own(&self, el: El) -> ((i32, i32), Option<frame::Mat>) {
        let (shift, matrix) = self.place();
        match frame::rotation_at(&self.graph.tree, el, self.graph.scale) {
            Some(r) => (shift, Some(matrix.map_or(r, |m| m.then(r)))),
            None => (shift, matrix),
        }
    }
}

impl crate::hit::Hit for HitSearch<'_, '_> {
    type Id = El;

    fn shows_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(Graph::exposed)
    }

    fn clips_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(frame::clips)
    }

    /// Through its own rotation: a rotated element is hit where it shows.
    /// Its rounded corners count: the pixel's center must be within them,
    /// on the shape its quad and its clip are painted with
    /// (`frame::shown_shape`, through `paint::corner_radii`). A clipping
    /// element's children are searched only where it holds the pixel, so a
    /// rounded clip cuts what is hit as it cuts what is seen.
    fn inside_at(&self, el: El) -> bool {
        let place = self.own(el);
        let s = self.graph.scale;
        // Its hit slop: whole device pixels, as its extent grows by
        // (`frame::hit_slop_px`), so the extent still bounds its hits.
        let Some(data) = self.graph.data(el) else { return false };
        let slop = frame::hit_slop_px(data, s);
        if !frame::device_bounds_in(&self.graph.tree, el, data, s, self.origin()).is_some_and(|bounds| self.holds_at(&frame::grown(&bounds, slop), place)) {
            return false;
        }
        let Some((shape, radii)) = frame::shown_shape_in(&self.graph.tree, el, self.origin()) else { return true };
        if radii.iter().all(|r| *r <= 0.0) {
            return true;
        }
        let (x, y) = self.center_at(place);
        let k = slop as f32;
        let corners = self.graph.tree.context(el).map_or(2.0, |data| data.style.corners);
        crate::paint::within_shape([shape.x * s - k, shape.y * s - k, shape.width * s + 2.0 * k, shape.height * s + 2.0 * k], radii.map(|r| if r > 0.0 { r * s + k } else { 0.0 }), corners, x, y)
    }

    /// Its extent is in its parent's content space (a rotated element's
    /// holds its subtree rotated).
    fn in_extent_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(|data| self.holds_at(&data.extent_in(), self.place()))
    }

    fn takes_at(&self, el: El) -> bool {
        self.graph.data(el).is_some_and(|data| data.style.pointer_events && data.kind != NodeKind::Anchor) && self.graph.shown(el)
    }

    fn enter(&mut self, el: El) -> Vec<El> {
        let mut kids = self.lists.pop().unwrap_or_default();
        let (shift, matrix) = self.own(el);
        let Some(data) = self.graph.data(el) else {
            kids.clear();
            self.places.push((shift, matrix));
            self.origins.push(self.origin());
            return kids;
        };
        let (sx, sy) = frame::scroll_shift(data, self.graph.scale);
        // Its children's frame: its corner (`frame::offset_px`).
        let frame = self.origin();
        let (ox, oy) = frame::offset_in(&self.graph.tree, el, frame);
        self.origins.push((frame.0 + ox, frame.1 + oy));
        match matrix {
            Some(m) => self.places.push((shift, Some(m.then(frame::Mat::translation((ox - sx) as f32, (oy - sy) as f32))))),
            None => {
                let (x, y) = crate::space::scrolled(shift.0, shift.1, sx, sy);
                self.places.push(((x.saturating_add(ox), y.saturating_add(oy)), None));
            }
        }
        Graph::paint_order(&self.graph.tree, el, data, &mut kids);
        kids
    }

    fn recycle(&mut self, kids: Vec<El>) {
        self.lists.push(kids);
    }

    fn leave(&mut self, _: El) {
        self.places.pop();
        self.origins.pop();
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
    if old.radius != new.radius || old.concentric != new.concentric {
        classes |= class::RADIUS;
    }
    // Children are clipped inside the border: a border change moves the
    // clip as well as the element's own drawing.
    if old.clip != new.clip || old.border != new.border {
        classes |= class::CLIP;
    }
    // A transform moves the subtree's drawing (its segments, what its
    // children are passed), its clip and where it may paint; so does
    // holding sticky.
    if old.transform != new.transform || old.sticky != new.sticky || old.layout_linear != new.layout_linear {
        classes |= class::INHERITED | class::LAYOUT | class::CLIP;
    }
    if paint_z(old) != paint_z(new) {
        classes |= class::Z;
    }
    classes
}

/// The z-index an element paints and is hit at: its own, or for a sticky
/// element without one 1, so it shows over the siblings scrolled under it
/// (as CSS paints a positioned box over its in-flow siblings).
pub(crate) fn paint_z(style: &Style) -> i32 {
    if style.z == 0 && style.sticky.is_some() { 1 } else { style.z }
}

/// Whether a style moves where its element shows at paint time (a
/// transform, or holding sticky): its ancestors are walked for it.
fn moves(style: &Style) -> bool {
    style.transform.is_some() || style.sticky.is_some() || style.layout_linear.is_some()
}

/// Whether a style's lengths read the window size.
fn reads_viewport(style: &Style) -> bool {
    use crate::style::Length::Screen;
    style.width == Screen
        || style.height == Screen
        || [style.min_w, style.min_h, style.max_w, style.max_h].contains(&Some(Screen))
}

crate::local::window_local! {
    static GRAPH: RefCell<Option<WindowState>> = RefCell::new(None);
}

crate::local::window_local! {
    /// The window's element columns (`Elements`): owned here, lent to the
    /// window's stages beside its state (`Graph`).
    static COLUMNS: RefCell<Option<Elements>> = RefCell::new(None);
}

/// `f` on the window lent with its columns; `None` when either is missing
/// or busy.
fn lend<R>(f: impl FnOnce(&mut Graph<'_>) -> R) -> Option<R> {
    GRAPH.with(|win| COLUMNS.with(|tree| {
        let mut win = win.try_borrow_mut().ok()?;
        let mut tree = tree.try_borrow_mut().ok()?;
        let mut graph = Graph { win: win.as_mut()?, tree: tree.as_mut()? };
        Some(f(&mut graph))
    }))
}


// Graph mutations waiting for the graph (`send`).
crate::local::window_local! {
    static COMMANDS: RefCell<alloc::collections::VecDeque<Command>> = RefCell::new(alloc::collections::VecDeque::new());
}

// The window is ending (`end_window`).
crate::local::window_local! {
    static ENDING: core::cell::Cell<bool> = core::cell::Cell::new(false);
}

/// Run `f` on the installed graph, or return `None` when there is none or it
/// is busy (an access from inside another, which the runtime never makes:
/// no user code, reactive flush or scheduler runs while the graph is
/// borrowed, see `reactive::request_flush`). Queued commands are applied
/// before and after `f`, so `f` sees every mutation sent before it.
pub(crate) fn with<R>(f: impl FnOnce(&mut Graph) -> R) -> Option<R> {
    debug_assert!(!crate::rx::in_rule(), "a rule reached the window (graph::with): a rule reads cells only; read the window through a cell the frame writes (bounds, caret places), reactive/FAMILIES.md 3.9");
    lend(|graph| {
        graph.apply_commands();
        let result = f(graph);
        graph.apply_commands();
        result
    })
}


/// The graph as it stands, its queued commands left queued: for what reads
/// it while another store is busy (the scene's layout measuring text).
pub(crate) fn peek<R>(f: impl FnOnce(&mut Graph) -> R) -> Option<R> {
    lend(f)
}

/// A mutation of the element graph from view code: bindings, cleanups and
/// reconciliation queue these instead of borrowing the graph, so a mutation
/// made while the graph is borrowed (from a destructor, or a reentrant
/// flush) waits for the borrow to end instead of failing.
pub(crate) enum Command {
    Style(El, Box<Style>),
    /// A style interned already (`Graph::intern_style`).
    SharedStyle(El, Arc<Style>),
    /// Layers interned already (`Graph::intern_layers`).
    SharedLayers(El, Layers),
    Canvas(El, Option<Rc<Vec<CanvasOp>>>),
    Anchor(El, Option<AnchorSpec>),
    Remove(El),
    /// The style layers that resolve an element's style and what each
    /// sets, in resolution order, for the inspector.
    Layers(El, Vec<(String, Vec<&'static str>)>),
    /// An overlay that takes focus when it opens and gives it back when
    /// it goes; with `trap`, Tab stays inside it meanwhile (a modal).
    FocusScope(El, bool),
}

/// An element's property a binding sets (`reactive/FAMILIES.md` §3.10, U1):
/// one of its input attributes, written by its binding family's delivery
/// straight into the element, not through the command queue.
pub(crate) enum Attr {
    Text(ElementText),
    TextSpans(Vec<crate::text::TextSpan>),
    /// The accessible name, and the message it came from.
    Label(ElementText, Option<crate::name::NameId>),
    /// The value as text, for assistive technology.
    ValueText(ElementText),
    /// A range's value, minimum and maximum, for assistive technology.
    Value(Option<[f32; 3]>),
    /// Whether Tab stops at a focusable element.
    TabStop(bool),
    /// Whether an element is inert (leaving): see `Node::inert`.
    Inert(bool),
    /// A state assistive technology reads.
    State(crate::a11y::State, bool),
    /// An app's state (`Names<kind::State>`), as its bit.
    StateBit(u32, bool),
    /// An offset the app asked for, applied after the next layout.
    ScrollTo((f32, f32)),
}

crate::local::window_local! {
    /// Attributes set while the graph was busy (from a destructor, or a
    /// flush inside a graph borrow): set when it is next free, in order.
    static PENDING: RefCell<Vec<(El, Attr)>> = RefCell::new(Vec::new());
}

/// Sets attribute `attr` of `el` now, or as soon as the graph is free.
pub(crate) fn set(el: El, attr: Attr) {
    let mut attr = Some(attr);
    let set = lend(|graph| {
        graph.apply_commands();
        graph.set_attr(el, attr.take().expect("not set yet"));
    }).is_some();
    if !set && let Some(attr) = attr { PENDING.with(|p| p.borrow_mut().push((el, attr))); }
}

/// Apply `command` to the graph now, after any queued before it, or queue it
/// while the graph is busy.
pub(crate) fn send(command: Command) {
    // The window ending: its elements go with the graph, whole.
    if matches!(command, Command::Remove(_)) && ENDING.with(|e| e.get()) { return; }
    COMMANDS.with(|commands| commands.borrow_mut().push_back(command));
    let _ = with(|_| ());
}

impl Graph<'_> {
    fn apply_commands(&mut self) {
        // Attributes set while the graph was busy, first: they were set
        // before anything queued now.
        let pending = PENDING.with(|p| core::mem::take(&mut *p.borrow_mut()));
        for (el, attr) in pending { self.set_attr(el, attr); }
        // First in, first out; commands sent while one applies join the
        // back.
        while let Some(command) = COMMANDS.with(|commands| commands.borrow_mut().pop_front()) {
            match command {
                Command::Style(el, style) => self.set_style(el, *style),
                Command::SharedStyle(el, style) => self.set_style_shared(el, style),
                Command::SharedLayers(el, layers) => if let Some(data) = self.data_mut(el) { data.extra_mut().layers = Some(layers); },
                Command::Canvas(el, canvas) => self.set_canvas(el, canvas),
                Command::Anchor(el, anchor) => self.set_anchor(el, anchor),
                Command::Remove(el) => self.remove(el),
                Command::FocusScope(el, trap) => {
                    let visible = self.focus.focused.and_then(|focused| self.data(focused)).is_some_and(|data| data.state & FOCUS_VISIBLE != 0);
                    self.win.focus.modals.push((el, self.win.focus.focused, visible, trap));
                    self.focus.modal_focus = Some((el, visible));
                }
                Command::Layers(el, layers) => {
                    if self.data(el).is_some() {
                        let layers = self.layer_lists.intern(layers);
                        if let Some(data) = self.data_mut(el) { data.extra_mut().layers = Some(layers); }
                    }
                }
            }
        }
    }

    /// Sets an element's attribute (`set`).
    fn set_attr(&mut self, el: El, attr: Attr) {
        match attr {
            Attr::Text(text) => self.set_text(el, text),
            Attr::TextSpans(spans) => self.set_spans(el, spans),
            // Applied after the next layout, against the content it lays
            // out: an offset written with the content that needs it (rows
            // inserted above, then the offset that keeps the reader's
            // place) is not clamped to the old content.
            Attr::ScrollTo(offset) => self.after_layout(AfterLayout::ScrollTo(el, offset)),
            Attr::Value(value) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).value = value;
                }
            }
            Attr::Label(text, key) => {
                if let Some(data) = self.data_mut(el) {
                    let semantics = data.extra_mut().semantics.get_or_insert_with(Default::default);
                    semantics.label = Some(text);
                    semantics.label_message = key;
                }
            }
            Attr::ValueText(text) => {
                if let Some(data) = self.data_mut(el) {
                    // Read aloud, not shaped: the isolation marks go.
                    let text = if text.as_str().contains(['\u{2068}', '\u{2069}']) { ElementText::Owned(crate::strings::strip_isolates(text.as_str()).0) } else { text };
                    data.extra_mut().semantics.get_or_insert_with(Default::default).value_text = Some(text);
                }
            }
            Attr::Inert(inert) => {
                let was = self.data(el).is_some_and(|data| data.inert);
                if let Some(data) = self.data_mut(el) {
                    data.inert = inert;
                }
                // Leaving: focus goes back now, not when it is removed.
                if inert && !was {
                    self.release_focus(el);
                }
            }
            Attr::TabStop(stop) => {
                if let Some(data) = self.data_mut(el) {
                    data.skip_tab = !stop;
                }
            }
            Attr::State(state, on) => {
                if state.is_semantic()
                    && let Some(data) = self.data_mut(el)
                {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).set(state, on);
                }
                self.set_state_bit(el, state.bit(), on);
                // A control disabled while pressed is no longer pressed (as
                // `:active` ends on a disabled button): the press does not
                // show, and it does not come back when the control is
                // enabled again before the release.
                if state == crate::a11y::State::Disabled && on {
                    self.set_state_bit(el, ACTIVE, false);
                }
            }
            Attr::StateBit(bit, on) => self.set_state_bit(el, bit, on),
        }
    }
}

/// The window is ending (its harness dropped): the app's cleanups no
/// longer take its elements off one by one; the graph, dropped with the
/// window, frees them at once.
pub(crate) fn end_window() {
    ENDING.with(|e| e.set(true));
}

pub(crate) fn installed() -> bool {
    GRAPH.with(|graph| graph.try_borrow().is_ok_and(|graph| graph.is_some()))
}


crate::local::window_local! {
    /// The window's size, as rules read it (with `env::Env::Window`): set
    /// with the graph's, read without reaching the window.
    static WINDOW_SIZE: core::cell::Cell<Xy<f32>> = core::cell::Cell::new(Xy::new(0.0, 0.0));
}

/// The window's size, for a rule (which tracks `env::Env::Window`).
pub(crate) fn window_size() -> Xy<f32> { WINDOW_SIZE.with(|s| s.get()) }

/// Install a fresh graph for a window of `width` × `height`. The text system
/// (fonts and shaping caches) carries over from the previous graph.
pub(crate) fn install(width: f32, height: f32) {
    let viewport = Xy::new(width, height);
    WINDOW_SIZE.with(|s| s.set(viewport));
    // Keep the fonts and shaping caches across graphs.
    let previous = GRAPH.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.take()));
    drop(COLUMNS.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.take())));
    let text = previous.map(|graph| graph.text).or_else(|| SPARE_TEXT.with(|spare| spare.borrow_mut().take())).unwrap_or_else(TextSystem::new);
    let body_style = Arc::new(Style::default());
    let mut tree = Elements::new(Node::new(NodeKind::Body, body_style));
    let body = tree.root();
    let mut win = WindowState {
        has_watchers: 0,
        text,
        body,
        overlay: body,
        viewport,
        layout_dirty: true,
        a11y_ids: alloc::collections::BTreeMap::new(),
        next_a11y: 1,
        paint_dirty: true,
        pointer: Pointer::default(),
        focus: Focus::default(),
        overlays: Overlays::default(),
        a11y: A11y::default(),
        tools: Tools::default(),
        pixel_scale: None,
        background: Rgba::WHITE,
        scrolled: Vec::new(),
        sticky: Vec::new(),
        concentric: Vec::new(),
        after_layout: Vec::new(),

        image_users: hashbrown::HashMap::new(),
        layout_defaults: crate::style::LayoutDefaults::CRAFT,
        ids: Vec::new(),
        styles: Styles::default(),
        layer_lists: LayerLists::default(),
        stale: frame::Stale::default(),
        stale_epoch: 0,
        scroll_travel: 0,
        scroll_epoch: 1,
        passes: 0,
        demand_rect: crate::damage::IRect { x0: 0, y0: 0, x1: 0, y1: 0 },
        themed: Vec::new(),
        themed_with: None,
        themed_stale: false,
        geometry_epoch: 1,
        settled_epoch: 0,
        state_epoch: 1,
        state_changes: Some(Vec::new()),
        extents_epoch: 0,
        dirty: Vec::new(),
        damage: Vec::new(),
        candidates: Vec::new(),
        flash_layout: Vec::new(),
        flash_paint: Vec::new(),
        flash_removed: Vec::new(),
        flash_shown: Vec::new(),
        flash_tracked: alloc::collections::BTreeMap::new(),
        flash_scopes: Vec::new(),
        frame: 0,
        full_repaint: true,
        scale: 1.0,
        framed: true,
        damage_memo: None,
        painted_theme: None,
        compositing: COMPOSITING.with(core::cell::Cell::get),
        clips_cut: CLIPS_CUT.with(core::cell::Cell::get),
        pixel_moves: PIXEL_MOVES.with(core::cell::Cell::get),
        moves: Vec::new(),
        compositor: compositor::Compositor::new(),
    };
    let mut graph = Graph { win: &mut win, tree: &mut tree };
    // The overlay layer: a window-sized absolute layer above everything,
    // which lets pointer events through except where its content is.
    if let Some(overlay) = graph.create(NodeKind::Box, body, None) {
        // Its children are each out of the flow, placed by their insets or
        // their anchors (`overlay`).
        let mut style = Style { position: crate::style::Position::Absolute, display: crate::style::Display::Overlay, pointer_events: false, ..Style::default() };
        style.inset = [Some(crate::style::Inset::Px(0.0)); 4];
        style.z = i32::MAX;
        graph.set_style(overlay, style);
        graph.overlay = overlay;
    }
    graph.take_pending_fonts();
    let replaced = GRAPH.with(|cell| cell.try_borrow_mut().ok().map(|mut slot| slot.replace(win)));
    let replaced_tree = COLUMNS.with(|cell| cell.try_borrow_mut().ok().map(|mut slot| slot.replace(tree)));
    drop(replaced);
    drop(replaced_tree);
}

/// Remove the graph. Its text system stays for the next one.
pub(crate) fn uninstall() {
    // Taken out first and dropped after the borrow ends: dropping elements
    // can run code that reads the graph.
    let graph = GRAPH.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.take()));
    let tree = COLUMNS.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.take()));
    if let Some(WindowState { text, .. }) = graph {
        SPARE_TEXT.with(|spare| *spare.borrow_mut() = Some(text));
    }
    drop(tree);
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

/// The window size.
pub fn viewport() -> Xy<f32> {
    with(|graph| graph.viewport).unwrap_or(Xy::new(0.0, 0.0))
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

impl Graph<'_> {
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
        self.tree.context(el)
    }

    /// `el`'s children in source order, where they use `order`
    /// (`Extra::reading`).
    pub(crate) fn reading(&self, el: El) -> Option<&Vec<El>> {
        self.data(el)?.extra()?.reading.as_ref()
    }

    fn reading_mut(&mut self, el: El) -> Option<&mut Vec<El>> {
        self.data_mut(el)?.extra_for(false)?.reading.as_mut()
    }

    pub(crate) fn data_mut(&mut self, el: El) -> Option<&mut Node> {
        self.tree.context_mut(el)
    }

    pub(crate) fn parent(&self, el: El) -> Option<El> {
        self.tree.parent(el)
    }

    /// The sibling just before `el` (O(1)).
    pub(crate) fn prev_sibling(&self, el: El) -> Option<El> {
        self.tree.prev_sibling(el)
    }

    /// The sibling just after `el` (O(1)).
    pub(crate) fn next_sibling(&self, el: El) -> Option<El> {
        self.tree.next_sibling(el)
    }

    /// `el`'s children, in order.
    pub(crate) fn children(&self, el: El) -> Vec<El> {
        self.tree.children(el).collect()
    }

    /// A new element under `parent`, before `before` or last; `None` when
    /// `parent` is gone.
    pub(crate) fn create(&mut self, kind: NodeKind, parent: El, before: Option<El>) -> Option<El> {
        self.create_inner(kind, parent, before, true)
    }

    /// [`create`](Self::create), then its style at once: a text element is
    /// shaped once, with its own style, not first with the default one.
    pub(crate) fn create_styled(&mut self, kind: NodeKind, parent: El, before: Option<El>, style: Style) -> Option<El> {
        let shared = self.styles.intern(style);
        self.create_shared(kind, parent, before, shared)
    }

    /// [`create_styled`](Self::create_styled) with a style interned
    /// already ([`intern_style`](Self::intern_style)): a template site's,
    /// the same for each of its rows.
    pub(crate) fn create_shared(&mut self, kind: NodeKind, parent: El, before: Option<El>, style: Arc<Style>) -> Option<El> {
        let restyles_text = style.text != crate::style::TextStyle::default();
        let el = self.create_inner(kind, parent, before, !restyles_text)?;
        self.set_style_shared(el, style);
        Some(el)
    }

    /// `style`, shared with an equal one an element holds.
    pub(crate) fn intern_style(&mut self, style: Style) -> Arc<Style> { self.styles.intern(style) }

    /// The inspector's layers, shared with an equal list an element holds.
    pub(crate) fn intern_layers(&mut self, layers: Vec<(String, Vec<&'static str>)>) -> Layers { self.layer_lists.intern(layers) }

    /// The default style, interned.
    pub(crate) fn default_style(&mut self) -> Arc<Style> { self.styles.default_style() }

    fn create_inner(&mut self, kind: NodeKind, parent: El, before: Option<El>, shape_text: bool) -> Option<El> {
        let style = self.styles.default_style();
        // Its layout parameters, direction and text style are the scene's,
        // resolved on the next pass (`take_resolved`).
        let node = Node::new(kind, style.clone());
        let el = self.tree.add(parent, before, node)?;
        // Made under the window's rules: under a scope or edit with other
        // rules (a direction, a shrink rule), its parameters follow those.
        // The scene resolves its style (`scene::Resolved`).
        self.tree.own_changed(el);
        if let Some(list) = self.reading_mut(parent) {
            let at = before.and_then(|before| list.iter().position(|&x| x == before)).unwrap_or(list.len());
            list.insert(at, el);
        }
        self.index_insert(el);
        if kind == NodeKind::Text && shape_text {
            self.refresh_text(el, true);
        }
        self.note_new(el, class::CREATED);
        self.layout_dirty = true;
        self.apply_order(parent);
        self.repaint_rules(parent);
        Some(el)
    }

    /// The element tree's store, for the mirror (`scene`).
    pub(crate) fn elements_mut(&mut self) -> &mut Elements { &mut self.tree }

    /// The element tree's store, for the mirror (`scene`).
    pub(crate) fn elements(&self) -> &Elements { &self.tree }

    /// Lay every element out again under `defaults`.
    pub(crate) fn set_layout_defaults(&mut self, defaults: crate::style::LayoutDefaults) {
        if self.layout_defaults == defaults {
            return;
        }
        self.layout_defaults = defaults;
        // The scene's root value carries them (`scene::Resolved`).
        self.layout_dirty = true;
        self.layout_dirty = true;
    }

    /// The layout rules `el` lays out under (`style::LayoutDefaults`),
    /// resolved down its ancestors: each node's mode (its own edit, else its
    /// parent's child edit, else its parent's mode, else `Inherit::DEFAULT`),
    /// its base from that mode (a terminal, or a lookup with its fallback),
    /// then its parent's child edit and its own edit over the base. Every
    /// step reads only ancestors, so it always ends.
    pub(crate) fn layout_rules(&self, el: El) -> crate::style::LayoutDefaults {
        // Where the scene resolves styles (`scene::Resolved`), the store
        // keeps no cache: a walk up the chain.
        let resolved = attribute::resolve::<RustVec, _, _>(&Rules(self), &mut hashbrown::HashMap::new(), el);
        #[cfg(debug_assertions)]
        assert_eq!(resolved.rules, self.layout_rules_walk(el), "cached layout rules differ from the walk");
        resolved.rules
    }

    /// One node's record from its parent's (`RulesNode::above_root` at the
    /// root): its mode (its own edit, else its parent's child edit, else its
    /// parent's mode), its base by that mode, then its parent's child edit
    /// and its own edit. `find` is what an `Offering` lookup from it finds: a
    /// scope entered at it, else its parent's rules if the parent offers,
    /// else the parent's `find`. It reads its own style and its parent's
    /// record only: the equation of `Rules`.
    fn resolve_rules(&self, node: El, previous: &RulesNode) -> RulesNode {
        rules_step(self.layout_defaults, self.data(node).map(|data| RulesOwn::of(&data.style, data.kind)), previous)
    }

    /// Keep `el`'s static, token-reading style in step with the window's
    /// theme (`restyle_themed`), with no rule of its own.
    pub(crate) fn read_tokens(&mut self, el: El, themed: Themed) {
        if self.themed_with.is_none() {
            self.themed_with = Some(crate::theme::current_theme());
        }
        let Some(data) = self.data_mut(el) else { return };
        let extra = data.extra_mut();
        let listed = extra.themed.is_some();
        extra.themed = Some(Box::new(themed));
        if !listed {
            self.themed.push(el);
        }
    }

    /// A subtree's theme changed: the token readers resolve again at the
    /// next `restyle_themed`, each under its subtree theme.
    pub(crate) fn subtree_theme_changed(&mut self) { self.themed_stale = true; }

    /// If the window's theme changed since the token readers were resolved,
    /// resolve them again under it (each under its subtree theme, which is
    /// built over the window's).
    pub(crate) fn restyle_themed(&mut self) {
        if self.themed.is_empty() {
            return;
        }
        let theme = crate::theme::current_theme();
        if !core::mem::take(&mut self.themed_stale) && self.themed_with.as_ref().is_some_and(|with| Rc::ptr_eq(with, &theme)) {
            return;
        }
        self.themed_with = Some(theme.clone());
        let mut listed = core::mem::take(&mut self.win.themed);
        let mut restyled: Vec<(El, Style)> = Vec::new();
        listed.retain(|&el| {
            let Some(themed) = self.tree.context(el).and_then(|data| data.extra()).and_then(|extra| extra.themed.as_deref()) else { return false };
            let own = themed.theme.as_ref().map_or_else(|| theme.clone(), |t| t.now());
            let mut style = Style::default();
            style.layout = themed.layout;
            themed.base.apply(&mut style, &own);
            restyled.push((el, style));
            true
        });
        self.win.themed = listed;
        for (el, style) in restyled {
            self.set_style(el, style);
        }
    }


    /// `layout_rules` resolved by walking the whole chain from the root.
    #[cfg(debug_assertions)]
    fn layout_rules_walk(&self, el: El) -> crate::style::LayoutDefaults {
        use crate::style::{Inherit, LayoutDefaults, LayoutEdit, Lookup, ScopeRules, Terminal};
        struct Resolved {
            rules: LayoutDefaults,
            offers: bool,
            mode: Inherit<LayoutDefaults>,
            scope: Option<ScopeRules>,
        }
        let mut chain = Vec::new();
        let mut at = Some(el);
        while let Some(node) = at {
            chain.push(node);
            at = self.parent(node);
        }
        chain.reverse();
        let window = self.layout_defaults;
        let terminal = |t: Terminal<LayoutDefaults>| match t {
            Terminal::Root => window,
            Terminal::Value(rules) => rules,
        };
        let same = |a: Option<ScopeRules>, b: Option<ScopeRules>| a.map(|s| s.id) == b.map(|s| s.id);
        let mut done: Vec<Resolved> = Vec::with_capacity(chain.len());
        for (i, &node) in chain.iter().enumerate() {
            let previous = i.checked_sub(1).map(|p| &done[p]);
            let Some(data) = self.data(node) else {
                done.push(Resolved { rules: window, offers: true, mode: Inherit::DEFAULT, scope: None });
                continue;
            };
            let style = &data.style;
            let parent_edit = i.checked_sub(1).and_then(|p| self.data(chain[p])).map_or(LayoutEdit::new(), |p| p.style.layout_for_children);
            // Its scope: the one it was built in; a text run is in its element's.
            let scope = style.layout.or_else(|| if data.kind == NodeKind::Text { previous.and_then(|p| p.scope) } else { None });
            let mode = style.layout_edit.inherit.or(parent_edit.inherit).or(previous.map(|p| p.mode)).unwrap_or(Inherit::DEFAULT);
            let offers = style.layout_edit.offers.or(parent_edit.offers).unwrap_or(true);
            let base = match mode {
                Inherit::From(t) => terminal(t),
                Inherit::Nearest(Lookup::Parent, or) => match previous {
                    Some(parent) if parent.offers => parent.rules,
                    _ => terminal(or),
                },
                Inherit::Nearest(Lookup::Scope, or) => scope.map_or(terminal(or), |scope| scope.rules),
                Inherit::Nearest(Lookup::Offering, or) => {
                    // Up the nodes: a scope entered between a node and its
                    // parent is nearer than the parent.
                    let mut j = i;
                    let mut found = None;
                    loop {
                        let here = if j == i { scope } else { done[j].scope };
                        let above = j.checked_sub(1).and_then(|p| done[p].scope);
                        if !same(here, above) && let Some(entered) = here {
                            found = Some(entered.rules);
                            break;
                        }
                        if j == 0 {
                            break;
                        }
                        if done[j - 1].offers {
                            found = Some(done[j - 1].rules);
                            break;
                        }
                        j -= 1;
                    }
                    found.unwrap_or(terminal(or))
                }
            };
            let rules = style.layout_edit.apply(parent_edit.apply(base));
            done.push(Resolved { rules, offers, mode, scope });
        }
        done.last().map_or(window, |last| last.rules)
    }

    /// A container with gap rules repaints when its children change.
    fn repaint_rules(&mut self, parent: El) {
        if self.data(parent).is_some_and(|data| data.style.gap_rules.iter().any(Option::is_some)) {
            let flags = crate::invalidation::flags_for(crate::invalidation::class::LAYOUT);
            self.invalidate_with(parent, flags & !frame::dirty::REGION);
        }
    }

    /// Lay `parent`'s children out by `order`, ties in source order.
    fn apply_order(&mut self, parent: El) {
        let Some(list) = self.reading(parent) else { return };
        let mut desired = list.clone();
        desired.retain(|&el| self.data(el).is_some());
        desired.sort_by_key(|&el| self.data(el).map_or(0, |data| data.style.order));
        if desired.iter().all(|&el| self.data(el).is_none_or(|data| data.style.order == 0)) {
            // Back to source order: no separate reading order needed.
            if let Some(extra) = self.data_mut(parent).and_then(|data| data.extra_for(false)) { extra.reading = None; }
        }
        if desired == self.children(parent) {
            return;
        }
        for &el in &desired {
            if self.tree.move_to(el, parent, None) {
                self.note_new(el, class::ORDER);
            }
        }
        self.drop_index(parent);
        self.layout_dirty = true;
    }

    /// Give `el` its id. Two live elements with one id are a mistake (a
    /// list keyed wrongly, a copy-pasted id): warned about, and lookups find
    /// the newer.
    pub(crate) fn set_id(&mut self, el: El, id: crate::name::Id) {
        if let Some(data) = self.data_mut(el) {
            data.id = Some(id);
        }
        if self.ids.len() <= id.index() {
            self.ids.resize(id.index() + 1, None);
        }
        if let Some(other) = self.ids[id.index()]
            && other != el
            && self.data(other).is_some()
        {
            crate::log::warn(alloc::format!("duplicate id {id} (2 live elements)"));
        }
        self.ids[id.index()] = Some(el);
    }

    /// The live element with `id`.
    pub(crate) fn find_id(&self, id: crate::name::Id) -> Option<El> {
        self.ids.get(id.index()).copied().flatten().filter(|&el| self.data(el).is_some())
    }

    /// The live element whose id's text form is `text`
    /// (`Page::Issues / Issues::Row(42)`): for scripts outside Rust.
    pub(crate) fn find_id_text(&self, text: &str) -> Option<El> {
        self.ids.iter().flatten().copied().find(|&el| self.data(el).and_then(Node::id).is_some_and(|id| alloc::format!("{id}") == text))
    }

    /// The id of `el` or of its nearest ancestor that has one.
    pub(crate) fn nearest_id(&self, el: El) -> Option<crate::name::Id> {
        let mut at = Some(el);
        while let Some(el) = at {
            if let Some(id) = self.data(el).and_then(Node::id) {
                return Some(id);
            }
            at = self.parent(el);
        }
        None
    }

    /// Remove `el` and its subtree.
    pub(crate) fn remove(&mut self, el: El) {
        if self.tree.parent(el).is_none() { return; }
        if !self.tools.made_at.is_empty() { self.tools.made_at.remove(&el); }
        if !self.image_users.is_empty() { for users in self.image_users.values_mut() { users.retain(|&u| u != el); } }
        let parent = self.parent(el);
        if let Some(parent) = parent
            && self.data(el).is_some_and(|data| paint_z(&data.style) != 0)
            && let Some(parent) = self.data_mut(parent)
        {
            parent.z_children = z_less(parent.z_children);
        }
        // The canvas still shows the subtree: repaint where it was.
        self.damage_removed(el);
        self.index_remove(el);
        self.release_focus(el);
        // Its token reading, keeping and flash scope go with its record;
        // the lists of them drop it as they find it gone.
        let mut watchers = 0;
        let mut stack = alloc::vec![el];
        let mut ids = Vec::new();
        let mut unstuck = Vec::new();
        while let Some(at) = stack.pop() {
            if let Some(data) = self.data(at) {
                watchers += usize::from(data.extra().is_some_and(|extra| extra.watches_has));
                if moves(&data.style) {
                    frame::count_transformed(false);
                }
                if data.style.sticky.is_some() {
                    unstuck.push(at);
                }
                ids.extend(data.id().map(|id| (id, at)));
            }
            stack.extend(self.children(at));
        }
        if !unstuck.is_empty() {
            self.sticky.retain(|s| !unstuck.contains(s));
        }
        for (id, at) in ids {
            if let Some(slot) = self.ids.get_mut(id.index())
                && *slot == Some(at)
            {
                *slot = None;
            }
        }
        if !self.tree.remove(el) {
            return;
        }
        // The removed subtree's own reading orders went with it.
        if let Some(parent) = parent
            && let Some(list) = self.reading_mut(parent)
        {
            list.retain(|&x| x != el);
        }
        if let Some(parent) = parent {
            self.repaint_rules(parent);
        }
        self.has_watchers -= watchers;
        // Its states no longer count toward its ancestors' `has` bits.
        if let Some(parent) = parent {
            self.refresh_has_above(parent);
        }
        let live = |tree: &Elements, el: &El| tree.contains(*el);
        self.win.pointer.hovered.retain(|el| live(&self.tree, el));
        self.win.pointer.pressed.retain(|el| live(&self.tree, el));
        if self.focus.focused.is_some_and(|el| !live(&self.tree, &el)) {
            self.focus.focused = None;
            // The removed subtree held the focus: its ancestors no longer do.
            if let Some(parent) = parent {
                self.set_focus_within(parent, false);
            }
        }
        for registry in [&mut self.win.scrolled, &mut self.win.overlays.anchored, &mut self.win.overlays.dismissable, &mut self.win.overlays.screen_sized] {
            registry.retain(|el| live(&self.tree, el));
        }
        self.layout_dirty = true;
    }

    /// Move `el` before `before` under its parent, or last.
    pub(crate) fn move_before(&mut self, el: El, before: Option<El>) {
        let Some(parent) = self.parent(el) else { return };
        // Under a parent that uses `order`, this moves the source order.
        if let Some(list) = self.reading_mut(parent) {
            list.retain(|&x| x != el);
            let at = before.and_then(|before| list.iter().position(|&x| x == before)).unwrap_or(list.len());
            list.insert(at, el);
            self.apply_order(parent);
            return;
        }
        if !self.tree.move_to(el, parent, before) {
            return;
        }
        if let Some(parent) = self.parent(el) {
            self.drop_index(parent);
        }
        // Its paint order changed: repaint it where it was and where it is.
        self.note_new(el, class::ORDER);
        self.layout_dirty = true;
    }

    /// Resolve concentric corners from the layout just solved, outer
    /// elements first (a concentric element may be another's ancestor):
    /// each corner the nearest rounded ancestor's radius less the
    /// element's insets from that corner (`shape::concentric`). An element
    /// whose radii change repaints, with its clip.
    pub(crate) fn resolve_concentric(&mut self) {
        if self.concentric.is_empty() {
            return;
        }
        let live: Vec<El> = self.concentric.iter().copied().filter(|&el| self.graph_has(el)).collect();
        self.concentric = live;
        let mut order: Vec<(usize, El)> = self.concentric.iter().map(|&el| (self.ancestors(el).len(), el)).collect();
        order.sort_by_key(|&(depth, _)| depth);
        for (_, el) in order {
            let Some(data) = self.data(el) else { continue };
            let mask = data.style.concentric;
            // Physical corners: right to left trades left and right.
            let mask = if data.rtl() { (mask & 0b0001) << 1 | (mask & 0b0010) >> 1 | (mask & 0b0100) << 1 | (mask & 0b1000) >> 1 } else { mask };
            let rounded = |graph: &Graph, a: El| graph.data(a).is_some_and(|d| d.style.concentric != 0 || frame::sided(d).radius.iter().any(|&r| r > 0.0));
            let ancestor = self.ancestors(el).into_iter().find(|&a| rounded(self, a));
            let radii = match (ancestor, frame::window_bounds(&self.tree, el)) {
                (Some(a), Some(inner)) => match (self.data(a), frame::window_bounds(&self.tree, a)) {
                    (Some(outer_data), Some(outer)) => {
                        let outer_radii = crate::paint::corner_radii(outer.width, outer.height, frame::sided(outer_data).radius);
                        crate::shape::concentric([outer.x, outer.y, outer.width, outer.height], outer_radii, [inner.x, inner.y, inner.width, inner.height])
                    }
                    _ => [0.0; 4],
                },
                _ => [0.0; 4],
            };
            let radii: [f32; 4] = core::array::from_fn(|c| if mask & (1 << c) != 0 { radii[c] } else { 0.0 });
            if self.data(el).is_some_and(|d| d.extra().map_or([0.0; 4], |x| x.concentric) != radii) {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().concentric = radii;
                }
                self.invalidate_with(el, crate::invalidation::flags_for(class::RADIUS | class::CLIP));
            }
        }
    }

    /// The ancestors of `el`, nearest first.
    fn ancestors(&self, el: El) -> Vec<El> {
        let mut out = Vec::new();
        let mut at = self.parent(el);
        while let Some(p) = at {
            out.push(p);
            at = self.parent(p);
        }
        out
    }

    fn graph_has(&self, el: El) -> bool {
        self.data(el).is_some_and(|data| data.style.concentric != 0)
    }

    /// What the stages changed that geometry's readers depend on.
    pub(crate) fn touched(&mut self) -> &mut elements::Touched { &mut self.tree.touched }

    /// The element in slot `index`, if one is.
    pub(crate) fn el_at(&self, index: u32) -> Option<El> { self.tree.at(index) }

    pub(crate) fn set_style(&mut self, el: El, style: Style) {
        if self.data(el).is_none() {
            return;
        }
        // Interned first: an unchanged style is then usually the same `Rc`;
        // an equal one held from before (another allocation) is no change
        // either.
        let shared = self.styles.intern(style);
        self.set_style_shared(el, shared);
    }

    /// [`set_style`](Self::set_style) with a style interned already
    /// ([`intern_style`](Self::intern_style)).
    pub(crate) fn set_style_shared(&mut self, el: El, shared: Arc<Style>) {
        // Kept: the style is its own for when it shows again; it shows
        // hidden meanwhile.
        let shared = match self.data_mut(el).and_then(|data| data.extra_for(false)).and_then(|extra| extra.kept.as_mut()) {
            Some(own) => {
                if Arc::ptr_eq(own, &shared) { return; }
                *own = shared.clone();
                self.hidden_style(&shared)
            }
            None => shared,
        };
        self.apply_style(el, shared);
    }

    /// `style` hidden, interned.
    fn hidden_style(&mut self, style: &Style) -> Arc<Style> {
        let mut hidden = style.clone();
        hidden.display = Display::Hidden;
        self.styles.intern(hidden)
    }

    /// Keep `el` (`on`): it stays with its subtree, its state and its
    /// records, but hidden, out of layout, paint, hit testing and reading,
    /// as if its style hid it, until it is no longer kept and shows as its
    /// style says. A keyed list keeps the rows that leave so that they come
    /// back without being built again.
    pub(crate) fn set_kept(&mut self, el: El, on: bool) {
        let Some(style) = self.data(el).map(|data| data.style.clone()) else { return };
        if on {
            if self.is_kept(el) { return; }
            if let Some(data) = self.data_mut(el) { data.extra_mut().kept = Some(style.clone()); }
            let hidden = self.hidden_style(&style);
            self.apply_style(el, hidden);
        } else if let Some(own) = self.data_mut(el).and_then(|data| data.extra_for(false)).and_then(|extra| extra.kept.take()) {
            self.apply_style(el, own);
        }
    }

    /// Whether `el` is kept (`set_kept`).
    pub(crate) fn is_kept(&self, el: El) -> bool { self.data(el).and_then(|data| data.extra()).is_some_and(|extra| extra.kept.is_some()) }

    fn apply_style(&mut self, el: El, shared: Arc<Style>) {
        if self.data(el).is_some_and(|data| Arc::ptr_eq(&data.style, &shared) || **data.style == *shared) {
            return;
        }
        self.tree.touched.note(el.slot_index() as u32);
        let style = &*shared;
        // Only its opacity, translation, scale or rotation changed (a fade,
        // a slide, a zoom or a turn): it may composite as an effect layer, and while it does,
        // the compositor applies them and nothing repaints.
        let only_opacity = self.compositing
            && self.data(el).is_some_and(|data| {
                let motion = |s: &Style| s.transform.map(|t| (t.translate, t.scale, t.rotate));
                (data.style.opacity != style.opacity || motion(&data.style) != motion(style)) && {
                    let mut same = (**data.style).clone();
                    same.opacity = style.opacity;
                    match (&mut same.transform, style.transform) {
                        (Some(t), Some(new)) => {
                            t.translate = new.translate;
                            t.scale = new.scale;
                            t.rotate = new.rotate;
                        }
                        (None, Some(new)) => same.transform = Some(new),
                        // A slide, zoom or turn that ends by dropping its
                        // transform.
                        (Some(_), None) => same.transform = None,
                        _ => {}
                    }
                    same == *style
                }
            });
        if only_opacity {
            self.note_fading(el);
            if self.data(el).is_some_and(|data| data.effect_root) {
                if let Some(data) = self.data_mut(el) {
                    // Whether it has a transform can change here too (none
                    // to a translation): the count of transformed elements
                    // follows, or a later removal leaves it short and every
                    // other transform paints as none.
                    if moves(&data.style) != moves(style) {
                        frame::count_transformed(moves(style));
                    }
                    let change = data.style.set_as(shared.clone(), class::INHERITED);
                    let _ = change.classes();
                }
                // Its segment stays (the compositor applies the opacity),
                // but the opacity it shows at follows: a later layer choice
                // reads it as what the canvas showed.
                let (mut opacity, mut visible) = (1.0, true);
                for a in self.chain(el) {
                    if let Some(above) = self.data(a) {
                        if !above.effect_root { opacity *= above.style.opacity; }
                        visible &= Graph::visible(above);
                    }
                }
                if let Some(data) = self.data_mut(el) {
                    data.segment.shown_opacity = if visible && Graph::visible(data) { opacity * data.style.opacity } else { 0.0 };
                }
                self.paint_dirty = true;
                return;
            }
        }
        if style.concentric != 0 && !self.concentric.contains(&el) {
            self.concentric.push(el);
        }
        let was_sticky = self.data(el).is_some_and(|data| data.style.sticky.is_some());
        if was_sticky != style.sticky.is_some() {
            if style.sticky.is_some() {
                self.sticky.push(el);
            } else {
                self.sticky.retain(|&s| s != el);
            }
        }
        let Some(data) = self.data_mut(el) else { return };
        if moves(&data.style) != moves(style) {
            frame::count_transformed(moves(style));
        }
        let classes = style_classes(&data.style, &style);
        let z_change = (paint_z(&data.style) != 0) != (paint_z(style) != 0);
        let (old_z, new_z) = (paint_z(&data.style), paint_z(style));
        let order_change = data.style.order != style.order;
        let raised = paint_z(style) != 0;
        let screen_sized = reads_viewport(&style);
        let sets_text = style.text != crate::style::TextStyle::default();
        let mut change = data.style.set_as(shared.clone(), classes);
        if *data.sets_text != sets_text {
            change = change.and(data.sets_text.set(sets_text));
        }
        // Its inherited attributes follow the edit of its inputs (before
        // `note`, which may lower it): kept if its own value is unchanged,
        // else resolved again in its subtree (`style::attribute::edited`).
        // The scene resolves it from its style (`scene::Resolved`).
        self.tree.own_changed(el);
        self.layout_dirty = true;
        if screen_sized && !self.overlays.screen_sized.contains(&el) {
            self.overlays.screen_sized.push(el);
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
        if order_change && let Some(parent) = self.parent(el) {
            if self.reading(parent).is_none() {
                // Until now the layout order was the source order.
                let children = self.children(parent);
                if let Some(data) = self.data_mut(parent) { data.extra_mut().reading = Some(children); }
            }
            self.apply_order(parent);
        }
    }

    pub(crate) fn set_text(&mut self, el: El, text: ElementText) {
        // Marked values (a message's arguments) become isolated ranges; the
        // marks are not part of the text.
        let (text, isolates) = if text.as_str().contains(['\u{2068}', '\u{2069}']) {
            let (text, isolates) = crate::strings::strip_isolates(text.as_str());
            (ElementText::Owned(text), isolates)
        } else {
            (text, Vec::new())
        };
        self.set_isolates(el, isolates);
        let Some(data) = self.data_mut(el) else { return };
        if data.text() == text.as_str() {
            return;
        }
        let change = data.text_part_mut().text.set(text);
        self.note(el, change);
        self.announce_from(el);
        self.refresh_text(el, true);
    }



    pub(crate) fn set_spans(&mut self, el: El, spans: Vec<crate::text::TextSpan>) {
        let Some(data) = self.data_mut(el) else { return };
        if data.text_spans() == &spans[..] {
            return;
        }
        data.text_part_mut().edit_rare(|rare| rare.spans = spans);
        // Shaped again (a run's weight changes its glyphs), and painted
        // again either way (its color does not).
        self.refresh_text(el, true);
        self.invalidate_with(el, crate::invalidation::flags_for(class::TEXT));
    }

    pub(crate) fn set_isolates(&mut self, el: El, isolates: Vec<(u32, u32)>) {
        let Some(data) = self.data_mut(el) else { return };
        if data.text_part.get().map_or(isolates.is_empty(), |part| part.isolates() == &isolates[..]) {
            return;
        }
        data.text_part_mut().edit_rare(|rare| rare.isolates = isolates);
        self.refresh_text(el, true);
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


    pub(crate) fn set_scroll(&mut self, el: El, scroll: Scroll) {
        if let Some(data) = self.data_mut(el) {
            let became = data.scroll().map(|old| (old.x, old.y)) != Some((scroll.x, scroll.y));
            let change = data.extra_mut().scroll.set(Some(scroll));
            self.scrolled.push(el);
            self.note(el, change);
            // Its layout parameters read the axes it scrolls on
            // (`scroll_containers_shrink`).
            if became {
                self.refresh_params(el);
            }
        }
    }

    /// Scroll `el` to `offset` (a scroll container): its content moves.
    /// Clamped to what its content allows now (`clamp_offset`); nothing
    /// changes, and nothing repaints, if neither the offset nor the limit
    /// does.
    pub(crate) fn scroll_to(&mut self, el: El, offset: (f32, f32)) {
        let max = self.scroll_max(el);
        let scale = self.scale;
        // Paint reads the scroll only as its content's device shift.
        let shift_before = self.data(el).map(|data| frame::scroll_shift(data, scale));
        if let Some(data) = self.data_mut(el)
            && let Some(state) = data.scroll()
        {
            let offset = (clamp_offset(offset.0, max.0), clamp_offset(offset.1, max.1));
            if offset == state.offset && max == state.max {
                return;
            }
            let before = state.offset;
            let change = data.extra_mut().scroll.update_as(class::SCROLL, |scroll| {
                if let Some(state) = scroll {
                    state.offset = offset;
                    state.max = max;
                }
            });
            if offset != before {
                self.tree.touched.note(el.slot_index() as u32);
                self.scroll_epoch += 1;
                let moved = (offset.0 - before.0).abs() + (offset.1 - before.1).abs();
                self.scroll_travel += (moved * self.scale) as i64 + 2;
                // Update flashes: its content moved.
                if self.flash_active() {
                    self.flash_layout.push(el);
                }
            }
            let shift_after = self.data(el).map(|data| frame::scroll_shift(data, scale));
            if self.layer_of_container(el).is_some() {
                // Composited: its layer lands elsewhere this frame (the
                // compositor composites it whole); nothing repaints.
                let _ = change.classes();
                self.paint_dirty = true;
                self.geometry_epoch += 1;
            } else if offset == before && shift_after == shift_before {
                // Only its limit changed (its content grew or shrank), and
                // not where its content lands: nothing it paints changed.
                let _ = change.classes();
            } else if let (Some(was), Some(now)) = (shift_before, shift_after)
                && self.move_scrolled(el, (was.0 - now.0, was.1 - now.1))
            {
                // Its content moved on the canvas, as a layer's would.
                let _ = change.classes();
                self.paint_dirty = true;
                self.geometry_epoch += 1;
            } else {
                self.note(el, change);
            }
            // What holds sticky in it moves against the scroll.
            let held: Vec<El> = self.sticky.iter().copied().filter(|&s| self.scroller_of(s) == Some(el)).collect();
            for s in held {
                self.unstick(s);
            }
        }
    }



    /// A sticky element's place changed: repaint it as a transform change.
    fn unstick(&mut self, el: El) {
        self.invalidate_with(el, crate::invalidation::flags_for(class::INHERITED | class::LAYOUT | class::CLIP));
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

    /// Show `image` in `el`, and repaint `el` when it updates.
    pub(crate) fn set_image(&mut self, el: El, image: Option<crate::image::ImageId>) {
        let shown = image.map(|id| (id.0, crate::image::version(id)));
        if let Some(data) = self.data_mut(el)
            && let Some(extra) = data.extra_for(shown.is_some())
        {
            let change = extra.image.set(shown);
            self.note(el, change);
        }
        for users in self.image_users.values_mut() { users.retain(|&u| u != el); }
        if let Some(id) = image { self.image_users.entry(id.0).or_default().push(el); }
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

    pub(crate) fn set_dismiss(&mut self, el: El, dismiss: Option<Held<Box<dyn Fn()>>>) {
        if let Some(data) = self.data_mut(el) {
            let registered = data.dismiss().is_some();
            if let Some(extra) = data.extra_for(dismiss.is_some()) {
                extra.dismiss = dismiss;
            }
            if !registered && self.data(el).is_some_and(|data| data.dismiss().is_some()) {
                self.overlays.dismissable.push(el);
            }
        }
    }


    /// Elements' layout rules and text styles, resolved with caches shared
    /// across the calls: a sweep over every element (the scene's style
    /// check) resolves each ancestor once, not once per descendant.
    pub(crate) fn style_resolver(&self) -> impl FnMut(El) -> (crate::style::LayoutDefaults, ResolvedText) + '_ {
        let (mut rules, mut text) = (hashbrown::HashMap::new(), hashbrown::HashMap::new());
        move |el| (attribute::resolve::<RustVec, _, _>(&Rules(self), &mut rules, el).rules, attribute::resolve::<RustVec, _, _>(&TextStyle(self), &mut text, el))
    }

    pub(crate) fn resolved_text(&self, el: El) -> ResolvedText {
        let resolved = attribute::resolve::<RustVec, _, _>(&TextStyle(self), &mut hashbrown::HashMap::new(), el);
        #[cfg(debug_assertions)]
        assert_eq!(resolved, self.resolved_text_walk(el), "cached text style differs from the walk");
        resolved
    }

    /// `resolved_text` folded down the whole chain from the root.
    #[cfg(debug_assertions)]
    fn resolved_text_walk(&self, el: El) -> ResolvedText {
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

    /// `el`'s own inputs to its layout parameters changed (its scroll
    /// axes, its anchor): the scene resolves them again.
    fn refresh_params(&mut self, el: El) {
        // The scene resolves them from its own inputs (`scene::Resolved`),
        // and `take_resolved` brings them back.
        self.tree.own_changed(el);
        self.layout_dirty = true;
    }

    /// Shape a text element's text with its inherited style. Unless
    /// `changed` (the text itself changed), an unchanged style keeps the
    /// shaped block.
    fn refresh_text(&mut self, el: El, changed: bool) {
        // Its style as the scene last resolved it; one not yet shaped is
        // shaped once it is resolved (`take_resolved`).
        let resolved = match self.data(el) {
            Some(data) if data.block().is_some() => data.text_style(),
            _ => {
                self.layout_dirty = true;
                return;
            }
        };
        self.refresh_text_with(el, resolved, resolved, changed);
    }

    /// `refresh_text` with its style resolved: `resolved`, where it was
    /// `was` when its block was last shaped.
    fn refresh_text_with(&mut self, el: El, was: ResolvedText, resolved: ResolvedText, changed: bool) {
        let Some(data) = self.data(el) else { return };
        let format = TextFormat {
            size: resolved.size,
            weight: resolved.weight,
            italic: resolved.italic,
            tracking: resolved.tracking,
            line_height: resolved.line_height,
            rtl: data.rtl(),
            family: resolved.font,
            features: resolved.features,
            stretch: resolved.stretch,
        };
        let unchanged = was == resolved && data.block().is_some_and(|block| block.format == format);
        if unchanged && !changed {
            return;
        }
        let no_wrap_changed = was.no_wrap != resolved.no_wrap;
        // Its text laid out again: what reads its carets runs again.
        self.tree.touched.note(el.slot_index() as u32);
        // The text is read in place: the tree and the text system are
        // separate fields.
        let Some(data) = self.tree.context(el) else { return };
        let isolates = data.text_part.get().map_or(&[][..], TextPart::isolates);
        let block = match resolved.transform {
            Transform::None => self.win.text.shared(data.text(), format, isolates, data.text_spans()),
            transform => self.win.text.shared(&transform_text(data.text(), transform), format, &[], &[]),
        };
        if let Some(data) = self.data_mut(el) {
            let part = data.text_part_mut();
            let change = part.block.set(Some(block));
            part.generation = TEXT_GENERATIONS.fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
            self.note(el, change);
        }
        self.tree.content_changed(el);
        if no_wrap_changed {
            self.refresh_params(el);
        }
        self.layout_dirty = true;
        self.paint_dirty = true;
    }

    /// Brings the store's copies of resolved styles up to date with the
    /// scene's (`scene::Resolved`), for the elements whose resolved value
    /// changed: what `refresh_params` and `refresh_text` did as each edit
    /// was made, done once a pass from the family's changes.
    pub(crate) fn take_resolved(&mut self, changed: Vec<(El, scene::Resolved)>) {
        for (el, resolved) in changed {
            let Some(data) = self.data(el) else { continue };
            let text = data.kind == NodeKind::Text;
            let (was_text, was_floor) = (data.text_style(), data.floor());
            let old = data.resolved.as_ref().map(|r| r.params.clone());
            let turned = data.rtl() != (resolved.layout_rules().dir == crate::style::Dir::Rtl);
            // Drawn mirrored when it turned, and its text runs the other way.
            let classes = if turned { class::INHERITED | class::LAYOUT | class::CLIP | class::RADIUS } else { 0 };
            let Some(data) = self.data_mut(el) else { continue };
            let change = data.resolved.set_as(Some(resolved.clone()), classes);
            self.note(el, change);
            if text {
                self.refresh_text_with(el, was_text, resolved.text, turned);
            }
            // Its text's min-content width changes with the same params.
            if was_floor != resolved.floor && text {
                self.tree.content_changed(el);
            }
            self.tree.params_changed(el, old.as_deref());
        }
    }


    /// The interaction state of `el`. Reactive through its state signal.
    /// The signal of `el`'s state bits (low half) and, once it asks for
    /// them (`watch_has`), its subtree's (high half).
    /// `el`'s state bits in the low half and, for an element that asks
    /// (`State::has`), its subtree's in the high half.
    pub(crate) fn state_word(&self, el: El) -> u64 {
        self.data(el).map_or(0, |data| u64::from(data.state) | (u64::from(data.extra().map_or(0, |extra| extra.has)) << 32))
    }

    /// Keep `el`'s `has` bits from now on: the states it or any descendant
    /// is in (`State::has`, a `:has()` restricted to states).
    pub(crate) fn watch_has(&mut self, el: El) {
        let Some(data) = self.data_mut(el) else { return };
        if data.extra().is_some_and(|extra| extra.watches_has) {
            return;
        }
        data.extra_mut().watches_has = true;
        self.has_watchers += 1;
        self.refresh_has(el);
    }

    /// Recompute a watcher's `has` bits from its subtree.
    fn refresh_has(&mut self, el: El) {
        let mut has = 0;
        let mut stack = alloc::vec![el];
        while let Some(at) = stack.pop() {
            if let Some(data) = self.data(at) {
                has |= data.state;
            }
            stack.extend(self.children(at));
        }
        let Some(data) = self.data_mut(el) else { return };
        let extra = data.extra_mut();
        if extra.has == has {
            return;
        }
        extra.has = has;
        // Its state word changed with them.
        self.note_state_change(el);
    }

    /// `el`'s state word changed: listed for `take_state_changes`.
    fn note_state_change(&mut self, el: El) {
        if let Some(changes) = &mut self.state_changes {
            if changes.len() < STATE_CHANGES_LISTED { changes.push(el) } else { self.state_changes = None }
        }
    }

    /// Refresh the `has` bits of the watchers among `el` and its ancestors.
    fn refresh_has_above(&mut self, el: El) {
        if self.has_watchers == 0 {
            return;
        }
        let mut at = Some(el);
        while let Some(current) = at {
            if self.data(current).and_then(Node::extra).is_some_and(|extra| extra.watches_has) {
                self.refresh_has(current);
            }
            at = self.parent(current);
        }
    }

    /// The nearest earlier sibling of `el`, or of an ancestor, named `name`
    /// as a peer.
    pub(crate) fn peer_of(&self, el: El, name: crate::name::NameId) -> Option<El> {
        let mut at = el;
        loop {
            let parent = self.parent(at)?;
            let siblings = self.children(parent);
            let index = siblings.iter().position(|&s| s == at)?;
            if let Some(&peer) = siblings[..index].iter().rev().find(|&&s| self.data(s).and_then(Node::peer) == Some(name)) {
                return Some(peer);
            }
            at = parent;
        }
    }

    /// The nearest ancestor of `el` that is a container named `name`, or
    /// of any name.
    pub(crate) fn container_of(&self, el: El, name: Option<crate::name::NameId>) -> Option<El> {
        let mut at = self.parent(el);
        while let Some(current) = at {
            if let Some(found) = self.data(current).and_then(Node::container)
                && name.is_none_or(|name| name == found)
            {
                return Some(current);
            }
            at = self.parent(current);
        }
        None
    }


    pub(crate) fn set_state_bit(&mut self, el: El, bit: u32, on: bool) {
        let Some(data) = self.data_mut(el) else { return };
        let state = if on { data.state | bit } else { data.state & !bit };
        if state == data.state {
            return;
        }
        data.state = state;
        self.state_epoch += 1;
        self.note_state_change(el);
        self.refresh_has_above(el);
    }

    /// The nearest ancestor of `el` (or `el`) in group `name`.
    pub(crate) fn group_of(&self, el: El, name: crate::name::NameId) -> Option<El> {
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
        let rect = self.tree.layout(el)?;
        Some(Bounds::new(crate::math::px(rect.x[0]), crate::math::px(rect.y[0]), crate::math::px(rect.x[1] - rect.x[0]), crate::math::px(rect.y[1] - rect.y[0])))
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
        // Where it shows: through paint-time transforms.
        let rect = self.tree.view(el).map_or(rect, |view| frame::transform_of(view).rect(&rect));
        // Under a rotation: the bounds of its corners through the scrolls
        // and rotations around it, in order.
        if let Some(corners) = frame::shown_corners(&self.tree, el, &rect, self.scale) {
            let (x0, x1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
            let (y0, y1) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
            return Some(Bounds::new(x0, y0, x1 - x0, y1 - y0));
        }
        let (dx, dy) = self.scroll_offset(el);
        Some(Bounds::new(rect.x - dx, rect.y - dy, rect.width, rect.height))
    }

    /// The map from `el`'s own frame (its box's top-left at the origin,
    /// before its own and its ancestors' paint-time transforms) to window
    /// coordinates: through its translations and scales, then the scrolls
    /// and rotations around it, in the order `bounds` applies them, so the
    /// corners of its box map to where `bounds` finds them.
    pub(crate) fn window_map(&self, el: El) -> Option<frame::Mat> {
        let rect = self.layout_rect(el)?;
        let a = self.tree.view(el).map_or(frame::Affine2::IDENTITY, frame::transform_of);
        // Own frame to shown layout coordinates.
        let shown = frame::Mat { a: a.sx, b: 0.0, c: 0.0, d: a.sy, e: a.sx * rect.x + a.tx, f: a.sy * rect.y + a.ty };
        if frame::rotations_of(&self.tree, el, self.scale).is_none() {
            let (dx, dy) = self.scroll_offset(el);
            return Some(frame::Mat::translation(-dx, -dy).then(shown));
        }
        // In device pixels, as `frame::shown_corners` maps them.
        let s = self.scale;
        let mut m = frame::Mat { a: s, b: 0.0, c: 0.0, d: s, e: 0.0, f: 0.0 }.then(shown);
        let mut at = Some(el);
        let mut first = true;
        while let Some(current) = at {
            let Some(data) = self.data(current) else { break };
            if !first {
                let (sx, sy) = frame::scroll_shift(data, s);
                m = frame::Mat::translation(-(sx as f32), -(sy as f32)).then(m);
            }
            if let Some(r) = frame::rotation_at(&self.tree, current, s) {
                m = r.then(m);
            }
            first = false;
            at = self.parent(current);
        }
        Some(frame::Mat { a: 1.0 / s, b: 0.0, c: 0.0, d: 1.0 / s, e: 0.0, f: 0.0 }.then(m))
    }

    /// Where a caret before byte `byte` of text element `el` sits: its
    /// window position and line height.
    /// `el`'s first child that is text.
    pub(crate) fn first_text_child(&self, el: El) -> Option<El> {
        self.tree.children(el).find(|&child| self.data(child).is_some_and(|data| data.kind == NodeKind::Text))
    }

    pub(crate) fn text_caret(&self, el: El, byte: usize) -> Option<Bounds> {
        let data = self.data(el)?;
        let block = data.block()?;
        let bounds = self.bounds(el)?;
        let wrap = if data.text_style().no_wrap { None } else { Some((bounds.width, self.scale)) };
        let (x, y) = block.caret(byte, wrap);
        Some(Bounds::new(bounds.x + x, bounds.y + y, 1.0, block.format.line_height))
    }

    /// The byte of text element `el` nearest the window point `(x, y)`.
    pub(crate) fn text_byte_at(&self, el: El, x: f32, y: f32) -> Option<usize> {
        let data = self.data(el)?;
        let block = data.block()?;
        let bounds = self.bounds(el)?;
        let wrap = if data.text_style().no_wrap { None } else { Some((bounds.width, self.scale)) };
        Some(block.byte_at(x - bounds.x, y - bounds.y, wrap).min(data.text().len()))
    }

    /// The extent of `el`'s children, for scrolling.
    pub(crate) fn content_size(&self, el: El) -> (f32, f32) {
        let Some(own) = self.layout_rect(el) else { return (0.0, 0.0) };
        let Some(data) = self.data(el) else { return (0.0, 0.0) };
        let mut right = own.right();
        let mut bottom = own.bottom();
        // The padding and border after the last child: the scrollport is
        // the padding box, so the content scrolls fully clear of the border.
        let end = (data.style.padding[1] + data.style.border[1].max(0.0), data.style.padding[2] + data.style.border[2].max(0.0));
        #[cfg(debug_assertions)]
        let (r0, b0) = (right, bottom);
        self.reach(el, end, &mut right, &mut bottom);
        #[cfg(debug_assertions)]
        {
            let (mut r1, mut b1) = (r0, b0);
            self.reach_every(el, end, &mut r1, &mut b1);
            debug_assert!((r1 - right).abs() <= 1e-3 && (b1 - bottom).abs() <= 1e-3, "a list's reach by runs is its rows': {right},{bottom} vs {r1},{b1}");
        }
        (right - own.x, bottom - own.y)
    }

    /// Widen `right` and `bottom` to what `el`'s content reaches, plus
    /// `end`: its children, and what overflows a child that does not clip
    /// (CSS's scrollable overflow counts descendants, so a row stretched to
    /// its scroller whose items run past it still scrolls). Only a child
    /// whose content overflows it (`facts().overflowing`) is looked into.
    fn reach(&self, el: El, end: (f32, f32), right: &mut f32, bottom: &mut f32) {
        use crate::math::px;
        let into = |child: El, right: &mut f32, bottom: &mut f32| {
            let clips = self.data(child).is_none_or(|data| data.style.clip || data.scroll().is_some());
            if !clips { self.reach(child, end, right, bottom); }
        };
        // A long list's rows, by their runs' reach (`Elements::runs_reach`).
        if let Some((far, over)) = self.tree.runs_reach(el) {
            if let (Some((x, y)), Some(own)) = (far, self.tree.layout(el)) {
                *right = right.max(px(own.x[0] + x) + end.0);
                *bottom = bottom.max(px(own.y[0] + y) + end.1);
            }
            for child in over { into(child, right, bottom); }
            return;
        }
        for child in self.children(el) {
            let Some(rect) = self.tree.layout(child) else { continue };
            *right = right.max(px(rect.x[1]) + end.0);
            *bottom = bottom.max(px(rect.y[1]) + end.1);
            if self.tree.overflowing(child) != [false; 2] { into(child, right, bottom); }
        }
    }

    /// `reach` row by row, for checks.
    #[cfg(debug_assertions)]
    fn reach_every(&self, el: El, end: (f32, f32), right: &mut f32, bottom: &mut f32) {
        for child in self.children(el) {
            let Some(rect) = self.tree.layout(child) else { continue };
            *right = right.max(crate::math::px(rect.x[1]) + end.0);
            *bottom = bottom.max(crate::math::px(rect.y[1]) + end.1);
            let clips = self.data(child).is_none_or(|data| data.style.clip || data.scroll().is_some());
            if !clips && self.tree.overflowing(child) != [false; 2] { self.reach_every(child, end, right, bottom); }
        }
    }

    /// A reactive accessor for `el`'s bounds, updated after every layout.
    /// `el`'s layout facts, packed: bit 0 overflowing across, bit 1 down,
    /// bit 2 first in its wrap line, bit 3 last, bit 4 in a wrap line; its
    /// line in the high half.
    pub(crate) fn facts_word(&self, el: El) -> u64 {
        let Some(facts) = self.tree.view(el).and_then(|view| view.facts()) else { return 0 };
        let bit = |on: bool, at: u32| u64::from(on) << at;
        bit(facts.overflowing[0], 0) | bit(facts.overflowing[1], 1) | bit(facts.first_in_line, 2) | bit(facts.last_in_line, 3) | bit(facts.line.is_some(), 4)
            | (u64::from(facts.line.unwrap_or(0)) << 32)
    }

    /// The signal of `el`'s layout facts (`facts_word`), kept after each
    /// layout with its bounds.
    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        if self.viewport != Xy::new(width, height) {
            self.scroll_epoch += 1; self.scroll_travel += i64::MAX / 4; { let t = &mut self.tree.touched; t.all = t.watched; }
            crate::rx::env::changed(crate::rx::env::Env::Window);
        }
        self.viewport = Xy::new(width, height);
        WINDOW_SIZE.with(|s| s.set(self.viewport));
        scene::viewport(&mut self.tree, self.win.viewport);
        // Screen lengths are the only parameters that read the window; the
        // solver re-evaluates whatever the new window size reaches.
        let screen_sized = self.overlays.screen_sized.clone();
        for el in screen_sized {
            // (Where the scene resolves styles, each reads the window in
            // its own inputs: `Own::viewport`.)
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
        self.pixel_scale = scale.and_then(|scale| craft_layout::PixelScale::new(crate::math::factor(scale)));
        self.scale = scale.filter(|scale| scale.is_finite() && *scale > 0.0).unwrap_or(1.0);
        frame::set_frame_scale(self.scale);
        self.layout_dirty = true;
        self.invalidate_all();
    }

    /// Rectangles moved (a layout or a scroll): extents need a new paint.
    /// Scroll each scroll container around `el`, innermost first, just
    /// enough that `el` shows in its scrollport (its padding box): the
    /// nearest edge, as `scrollIntoView({block: 'nearest'})`.
    pub(crate) fn scroll_into_view(&mut self, el: El) {
        let mut at = self.parent(el);
        while let Some(scroller) = at {
            at = self.parent(scroller);
            let Some(data) = self.data(scroller) else { continue };
            let Some(scroll) = data.scroll() else { continue };
            let offset = scroll.offset;
            let (Some(target), Some(outer)) = (self.bounds(el), self.bounds(scroller)) else { continue };
            let (port, _) = frame::clip_box(&outer, data);
            let nearest = |lo: f32, hi: f32, plo: f32, phi: f32| {
                if hi - lo > phi - plo || lo < plo { lo - plo } else if hi > phi { hi - phi } else { 0.0 }
            };
            let dx = if scroll.x { nearest(target.x, target.right(), port.x, port.right()) } else { 0.0 };
            let dy = if scroll.y { nearest(target.y, target.bottom(), port.y, port.bottom()) } else { 0.0 };
            if dx != 0.0 || dy != 0.0 {
                self.scroll_to(scroller, (offset.0 + dx, offset.1 + dy));
                self.geometry_changed();
            }
        }
    }

    /// Counts layouts and scrolls: it changes when anything moved.
    pub(crate) fn scroll_offsets_hash(&self) -> u64 {
        self.geometry_epoch
    }

    pub(crate) fn geometry_changed(&mut self) {
        self.geometry_epoch += 1;
    }

    /// A layout pass starts, if one is due: the window it lays out in.
    pub(crate) fn pass_begin(&mut self) -> Option<Xy<craft_layout::Lu>> {
        if !self.layout_dirty { return None; }
        self.layout_dirty = false;
        self.paint_dirty = true;
        // A pass that moves nothing (a style edit) keeps the geometry
        // (`pass_scene`).
        Some(Xy::new(crate::math::lu(self.viewport.x), crate::math::lu(self.viewport.y)))
    }

    /// A pass the scene laid out: its rectangles taken, and the pass
    /// ended. `None` (the scene was busy, which the frame never leaves it):
    /// the layout stays due.
    pub(crate) fn pass_scene(&mut self, laid: Option<Laid>) {
        let Some((rects, shifted)) = laid else {
            self.layout_dirty = true;
            return;
        };
        if !rects.is_empty() || !shifted.is_empty() {
            self.geometry_epoch += 1;
        }
        let stats = self.tree.publish(rects.into_iter().map(|(el, (old, new))| (el, old, new)).collect(), shifted);
        self.pass_end(Ok(stats));
    }

    /// A layout pass's end: its result counted, anchored overlays placed
    /// (which may make another pass due).
    pub(crate) fn pass_end(&mut self, result: Result<craft_layout::BatchLayoutStats, craft_layout::BatchLayoutError>) {
        self.passes += 1;
        match result {
            Ok(stats) => self.tools.work.layout += stats.computed as u64,
            Err(error) => crate::log::warn(alloc::format!("layout failed: {error:?}")),
        }
        self.place_anchored();
    }

    /// After the passes: what reads the settled geometry.
    pub(crate) fn solve_end(&mut self) {
        // What reads the settled geometry, unless the passes moved nothing
        // since it last read it (a pass for a style edit alone).
        let moved = self.geometry_epoch != self.settled_epoch;
        // A sticky element's offset reads the geometry around it.
        if moved {
            for s in self.sticky.clone() {
                self.unstick(s);
            }
        }
        self.run_after_layout();
        // Content may have shrunk: keep every offset within its new limit.
        if moved {
            for el in self.scrolled.clone() {
                if let Some(scroll) = self.data(el).and_then(|data| data.scroll()) {
                    self.scroll_to(el, scroll.offset);
                }
            }
        }
        self.settled_epoch = self.geometry_epoch;
    }


    /// Whether `el` paints and takes the pointer: its own `visible`
    /// setting, else its nearest ancestor's (`Style::visible`).
    pub(crate) fn shown(&self, el: El) -> bool {
        let mut at = Some(el);
        while let Some(node) = at {
            if let Some(visible) = self.data(node).and_then(|data| data.style.visible) { return visible; }
            at = self.parent(node);
        }
        true
    }

    pub(crate) fn visible(data: &Node) -> bool {
        data.style.display != Display::Hidden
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
    pub(crate) fn paint_order(tree: &Elements, el: El, data: &Node, out: &mut Vec<El>) {
        out.clear();
        out.extend(tree.children(el));
        if data.z_children > 0 {
            // By z, ties in tree order (`zorder::z_order`, verified).
            let z: Vec<i32> = out.iter().map(|child| tree.context(*child).map_or(0, |data| paint_z(&data.style))).collect();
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
        frame::set_frame_scale(self.scale);
        let mut search = HitSearch { graph: self, x: pixel(x), y: pixel(y), places: vec![((0, 0), None)], origins: vec![(0, 0)], lists: Vec::new() };
        crate::hit::hit::<crate::memory::Heap, _>(&mut search, self.body, prune)
    }

    /// `el` and its ancestors as the app built them: from the top of a
    /// portal, on through the element that opened it rather than the
    /// overlay layer it draws in.
    pub(crate) fn logical_path(&self, el: El) -> Vec<El> {
        let mut path = Vec::new();
        let mut current = Some(el);
        while let Some(id) = current {
            let Some(data) = self.data(id) else { break };
            path.push(id);
            current = data.extra().and_then(|extra| extra.opened_by).or_else(|| self.parent(id));
        }
        path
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


    /// The first focusable element in `el`'s subtree.
    pub(crate) fn first_focusable(&self, el: El) -> Option<El> {
        let mut stack = alloc::vec![el];
        while let Some(at) = stack.pop() {
            let data = self.data(at)?;
            if !Self::exposed(data) {
                continue;
            }
            if Self::takes_focus(data) {
                return Some(at);
            }
            stack.extend(self.reading_children(at, &[]).into_iter().rev());
        }
        None
    }


    /// The text shown by `el` and its descendants, for tests and lookups.
    /// The message `el`'s content came from: its one visible text, if that
    /// was made from a message.
    pub(crate) fn content_message(&self, el: El) -> Option<crate::name::NameId> {
        let mut found = None;
        let mut texts = 0;
        let mut stack = vec![el];
        while let Some(id) = stack.pop() {
            let Some(data) = self.data(id) else { continue };
            if !Self::visible(data) {
                continue;
            }
            if data.kind == NodeKind::Text && !data.text().is_empty() {
                texts += 1;
                found = data.extra().and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.label_message);
            }
            stack.extend(self.children(id));
        }
        if texts == 1 { found } else { None }
    }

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

    /// The ids this file names.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    #[allow(dead_code)]
    enum Ids {
        Title,
        List,
        Row(u32),
        D(u32),
    }

    impl crate::name::Names<crate::name::kind::Id> for Ids {}

    use crate::app::Harness;
    use crate::prelude::*;
    use crate::style::{px, rgb};
    use crate::name::Id;
    use super::{TextStyle, with};
    use crate::style::attribute;

    /// A title over 40 rows in a scrolling list.
    fn rows<'b>(_: &mut Ui<'b>) -> View<'b> {
        column()
            .p_2()
            .gap_2()
            .child(column().id(Ids::Title).h_8().child(crate::rx::Text::untranslated("Rows")))
            .child(
                column()
                    .id(Ids::List)
                    .h_64()
                    .overflow_y_scroll()
                    .children((0..40).map(|i| column().id(Ids::Row(i as u32)).h_6().px_2().child(crate::rx::label(crate::rx::Text::data(alloc::format!("Row {i}")))).on(crate::rx::Click, |_, _| {}))),
            )
            .into()
    }

    /// After a paint, hit testing prunes subtrees by their recorded extents;
    /// it must find exactly what the full walk finds, scrolled or not.
    #[test]
    fn pruned_hits_match_the_full_walk() {
        let mut h = Harness::rx(300.0, 400.0, rows);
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
        h.scroll(Ids::List, 90.0);
        check(&mut h);
    }

    /// Inherited style attributes (`style::attribute`): a text style edit
    /// reaches the subtree; an edit that leaves an element's resolved style
    /// as it was changes no value, and its cached values stay; a removed
    /// subtree's values go.
    #[test]
    fn text_style_edits_reach_the_subtree_or_cut_off() {
        let (inner, shown) = (HostCell::new(None::<u32>), HostCell::new(true));
        let (i, sh) = (inner.clone(), shown.clone());
        let mut h = Harness::rx(200.0, 200.0, move |cx| {
            let inner = cx.derive(move |cx| i.get(cx));
            column().text_color(rgb(0x112233)).child(show(move |cx| sh.get(cx)).then(move |_| {
                column().id(Ids::D(0)).style_with(move |cx, s| match cx[inner] { Some(c) => s.text_color(rgb(c)), None => s })
                    .child(column().child(crate::rx::label(crate::rx::Text::data("deep")).id(Ids::D(1))))
                    .into()
            })).into()
        });
        h.frame();
        let deep = || with(|graph| graph.find_id(Id::new(Ids::D(1))).map(|el| graph.resolved_text(el).color)).flatten();
        let outer = deep().unwrap();
        // The color it inherits anyway, set on the element itself: its
        // resolved style is the same.
        inner.set(Some(0x112233));
        h.frame();
        assert_eq!(deep(), Some(outer));
        // Another color: the subtree follows.
        inner.set(Some(0x445566));
        h.frame();
        assert_eq!(deep(), Some(rgb(0x445566).into()));
        assert_ne!(deep(), Some(outer));
        // Removed: it is gone.
        let el = with(|graph| graph.find_id(Id::new(Ids::D(1)))).flatten().unwrap();
        shown.set(false);
        h.frame();
        assert!(with(|graph| !graph.tree.contains(el)).unwrap());
    }

    /// User code that runs while a row is disposed (a destructor of a
    /// value the row owns) can write host state and settle the window
    /// without a borrow failing.
    #[test]
    fn user_code_during_disposal_cannot_panic() {
        struct Noisy(HostCell<u32>);
        impl Drop for Noisy {
            fn drop(&mut self) {
                self.0.update(|n| *n += 1);
                crate::app::settle();
            }
        }
        let (items, drops) = (HostCell::new(alloc::vec![1u32, 2, 3]), HostCell::new(0u32));
        let (i, d) = (items.clone(), drops.clone());
        let mut h = Harness::rx(200.0, 200.0, move |_| crate::rx::for_each(move |cx| i.get(cx)).key(|row: &u32| *row).row(move |row| {
            let item = row.item;
            let noisy: &Noisy = row.cx.alloc(Noisy(d.clone()));
            column().h_4().child(text(move |cx| crate::rx::Text::data(alloc::format!("Row {}", cx[item])))).on(crate::rx::Click, move |_, _| { let _ = noisy; }).into()
        }));
        h.frame();
        items.set(alloc::vec![2]);
        h.frame();
        items.set(alloc::vec![]);
        h.frame();
        drop(h);
        assert!(drops.peek() >= 2, "{}", drops.peek());
    }

    /// A very deep element tree costs heap, not native stack: mounting,
    /// layout, painting (full and incremental), hit testing and removal
    /// all run on a thread with a small stack.
    #[test]
    fn deep_trees_need_no_deep_stack() {
        let handle = std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(|| {
                let depth = 20_000;
                let shown = HostCell::new(true);
                let s = shown.clone();
                let mut h = Harness::rx(300.0, 200.0, move |_| show(move |cx| s.get(cx)).then(move |_| {
                    let mut node = column().w_4().h_4().bg(rgb(0x2563eb)).on(crate::rx::Click, |_, _| {});
                    for _ in 0..depth {
                        node = column().child(node);
                    }
                    node.into()
                }).into());
                let _ = h.paint();
                let _ = h.frame();
                assert!(crate::graph::with(|graph| graph.hit(2.0, 2.0)).flatten().is_some());
                shown.set(false);
                let _ = h.frame();
                h.element_count()
            })
            .unwrap();
        assert!(handle.join().unwrap() < 10);
    }

    /// Dropping a window frees everything it made: no element of it stays
    /// in the graph, and the app's scope and cells go with it.
    #[test]
    fn a_dropped_window_frees_its_memory() {
        let made = HostCell::new(0u32);
        let m = made.clone();
        let h = Harness::rx(300.0, 300.0, move |cx| {
            let n = cx.input(3i32);
            m.update(|c| *c += 1);
            column()
                .children((0..50).map(|i| column().id(Ids::D(i as u32)).on(crate::rx::Click, move |cx, _| cx[n] = i).child(text(move |cx| crate::rx::Text::data(alloc::format!("{}", cx[n]))))))
                .child(show(move |cx| cx[n] > 1).then(|_| column().child(crate::rx::Text::untranslated("shown")).into()))
                .into()
        });
        assert!(h.element_count() > 100);
        drop(h);
        assert_eq!(crate::graph::with(|graph| graph.all().len()).unwrap_or(0), 0, "no element of the window stays");
        assert_eq!(made.peek(), 1);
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
        let count = HostCell::new(40usize);
        let c = count.clone();
        let mut h = Harness::rx(300.0, 400.0, move |_| column()
            .id(Ids::List)
            .h_64()
            .overflow_y_scroll()
            .child(crate::rx::for_each(move |cx| (0..c.get(cx)).collect::<alloc::vec::Vec<_>>()).key(|i: &usize| *i).row(|row| {
                let i = row.cx[row.item];
                column().h_6().child(crate::rx::label(crate::rx::Text::data(alloc::format!("Row {i}")))).into()
            }))
            .into());
        let state = |h: &mut Harness| {
            h.frame();
            crate::graph::with(|graph| {
                let el = graph.all().into_iter().find(|&el| graph.data(el).and_then(|data| data.id()) == Some(Id::new(Ids::List))).unwrap();
                let scroll = graph.data(el).and_then(|data| data.scroll()).unwrap();
                (scroll.offset.1, scroll.max.1, crate::graph::frame::scroll_shift(graph.data(el).unwrap(), graph.scale).1)
            })
            .unwrap()
        };
        h.scroll(Ids::List, 10_000.0);
        let (offset, max, shift) = state(&mut h);
        assert!(max > 0.0 && offset == max && shift as f32 == max.floor(), "{offset} {max} {shift}");
        h.scroll(Ids::List, f32::NAN);
        assert_eq!(state(&mut h).0, offset);
        count.set(12);
        let (offset, max, shift) = state(&mut h);
        assert!(offset <= max && offset == max && shift as f32 <= max, "after shrinking: {offset} {max} {shift}");
        count.set(3);
        assert_eq!(state(&mut h), (0.0, 0.0, 0));
    }

    /// At a fractional scale and fractional scroll offsets, the pruned and
    /// full searches still agree: both test device pixels against the
    /// rounded scroll shift painting uses. (Testing logical bounds against
    /// the exact offset, as hit testing once did, disagreed with pruning at
    /// 188 of these points.)
    #[test]
    fn pruned_hits_match_at_fractional_scroll_and_scale() {
        let mut h = Harness::rx(300.0, 400.0, rows);
        crate::graph::with(|graph| graph.scale = 1.5);
        let mut bad = 0;
        for scroll in [0.4f32, 0.4, 0.3, 7.7, 0.2] {
            h.scroll(Ids::List, scroll);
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
        let _ = px(0.0);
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

/// A visible text, the colors it is drawn with and on, and their WCAG
/// contrast ratio ([`crate::app::Harness::text_contrasts`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TextContrast {
    pub text: String,
    /// The text's color as seen (its opacity applied over the background).
    pub color: Rgba,
    pub background: Rgba,
    pub ratio: f32,
    /// WCAG's large text (24 px, or 18.67 px bold): it needs 3, not 4.5.
    pub large: bool,
}

impl TextContrast {
    /// Whether it meets WCAG 2 AA: 4.5, or 3 for large text.
    pub fn meets_aa(&self) -> bool {
        self.ratio >= if self.large { 3.0 } else { 4.5 }
    }
}

fn average(colors: impl Iterator<Item = Rgba>) -> Rgba {
    let (mut sum, mut n) = ([0.0f32; 4], 0.0f32);
    for c in colors { sum[0] += c.r; sum[1] += c.g; sum[2] += c.b; sum[3] += c.a; n += 1.0; }
    Rgba { r: sum[0] / n, g: sum[1] / n, b: sum[2] / n, a: sum[3] / n }
}


crate::local::ui_local! {
    static RECORD_SITES: core::cell::Cell<bool> = core::cell::Cell::new(false);
}

/// Whether to record where each element is built from now on (for the
/// inspector: "made at file:line"). Test harnesses and developer tools turn
/// it on; an app that does not pays nothing per element.
pub fn record_sites(on: bool) {
    RECORD_SITES.with(|r| r.set(on));
}

pub(crate) fn recording_sites() -> bool {
    RECORD_SITES.with(|r| r.get())
}

/// Work the engine did, counted separately so a change can be checked for
/// costing only what it should (`Harness::work`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Layout: sizing producers evaluated (the layout engine's own count;
    /// a full first solve reports none).
    pub layout: u64,
    /// Paint: elements whose paint operations were rebuilt or moved.
    pub painted: u64,
    /// Paint: of those, the ones only moved, their segments reused
    /// (`docs/history/FRAMEWORK.md` §6.4).
    pub reused: u64,
}

/// A press on a drag source (`events::pointer_down`) and, once a drag, its
/// data.
pub(crate) struct Drag {
    pub source: El,
    pub from: (f32, f32),
    pub data: Option<crate::events::DragData>,
}

/// An image's pixels changed (`image::update`): the elements showing it
/// repaint, and nothing else does.
pub(crate) fn image_changed(image: crate::image::ImageId) {
    with(|graph| {
        let users = graph.image_users.get(&image.0).cloned().unwrap_or_default();
        for el in users { graph.set_image(el, Some(image)); }
    });
}

/// A request that needs the next layout (`pipeline`'s post-layout phase):
/// it reads or limits by geometry the layout is about to change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AfterLayout {
    /// Scroll an element to an offset the app wrote, clamped to the content
    /// the layout produced (rows inserted above, then the offset that keeps
    /// the reader's place).
    ScrollTo(El, (f32, f32)),
    /// Scroll an element focused from the keyboard or the program into view.
    Reveal(El),
}

impl Graph<'_> {
    /// Ask for `request` after the next layout. A newer request of the
    /// same kind for the same element replaces the older; reveals keep only
    /// the last (focus moved on).
    pub(crate) fn after_layout(&mut self, request: AfterLayout) {
        self.after_layout.retain(|r| match (r, &request) {
            (AfterLayout::ScrollTo(a, _), AfterLayout::ScrollTo(b, _)) => a != b,
            (AfterLayout::Reveal(_), AfterLayout::Reveal(_)) => false,
            _ => true,
        });
        self.after_layout.push(request);
    }

    /// Whether a layout pass is needed: the layout changed, or requests
    /// wait for one.
    pub(crate) fn needs_layout(&self) -> bool {
        self.layout_dirty || !self.after_layout.is_empty()
    }

    /// The post-layout phase: the requests in the order asked, scrolls
    /// before reveals (a reveal reads where the scrolls left things).
    fn run_after_layout(&mut self) {
        let mut requests = core::mem::take(&mut self.after_layout);
        requests.sort_by_key(|r| matches!(r, AfterLayout::Reveal(_)));
        for request in requests {
            match request {
                AfterLayout::ScrollTo(el, offset) => {
                    let current = self.data(el).and_then(|data| data.scroll()).map_or((0.0, 0.0), |scroll| scroll.offset);
                    crate::events::scroll_by(self, el, (offset.0 - current.0, offset.1 - current.1));
                }
                AfterLayout::Reveal(el) => self.reveal(el),
            }
        }
    }
}

impl Graph<'_> {
    /// What conditions read changes with: the state bits and the layout.
    pub(crate) fn condition_epoch(&self) -> (u64, u64) {
        (self.state_epoch, self.geometry_epoch)
    }

    /// The elements whose state changed since the last call (`None`: more
    /// than are listed; treat every element as changed).
    pub(crate) fn take_state_changes(&mut self) -> Option<Vec<El>> {
        self.state_changes.replace(Vec::new())
    }
}

/// Where the pointer is and what it holds: hovered and pressed paths, its position, a drag.
#[derive(Default)]
pub(crate) struct Pointer {
    pub(crate) hovered: Vec<El>,
    pub(crate) pressed: Vec<El>,
    pub(crate) at: Option<(f32, f32)>,
    /// A press on a drag source, and once it moves past the slop, the
    /// data it carries.
    pub(crate) drag: Option<Drag>,
}

/// Focus: the focused element, where focus returns when an overlay closes, the open modals and focus scopes.
#[derive(Default)]
pub(crate) struct Focus {
    pub(crate) focused: Option<El>,
    /// Where focus goes after the focused element was removed with its
    /// overlay: the element the overlay is anchored to, and whether focus
    /// was visible. `app::settle` applies it.
    pub(crate) focus_return: Option<(El, bool)>,
    /// Open modal overlays, oldest first, each with what had focus when it
    /// opened. Tab stays inside the newest; closing it gives focus back.
    pub(crate) modals: Vec<(El, Option<El>, bool, bool)>,
    /// A modal that just opened: focus moves into it once it is built.
    pub(crate) modal_focus: Option<(El, bool)>,
}

/// Overlays: anchored elements, what a press outside or Escape dismisses, elements sized to the window.
#[derive(Default)]
pub(crate) struct Overlays {
    pub(crate) anchored: Vec<El>,
    pub(crate) dismissable: Vec<El>,
    /// Elements whose size reads the window (`w_screen`, `h_screen`).
    pub(crate) screen_sized: Vec<El>,
}

/// Assistive technology: reading order around overlays, live regions and what they said.
#[derive(Default)]
pub(crate) struct A11y {
    /// What live regions said, in order, for assistive technology to read
    /// (`Harness::announcements`); what each last said is its own
    /// (`Extra::live_said`), as is a parent's reading order
    /// (`Extra::reading`).
    pub(crate) announcements: Vec<String>,
}

/// Developer tools: where elements were built, and the work counted for `Harness::work`.
#[derive(Default)]
pub(crate) struct Tools {
    /// Where each element was built (the builder's caller), while
    /// [`record_sites`] is on: what the inspector shows, so a style can be
    /// traced to the line that wrote it. Off, nothing is kept per element.
    pub(crate) made_at: hashbrown::HashMap<El, &'static core::panic::Location<'static>>,
    /// The work done since it was last read (`Harness::work`).
    pub(crate) work: Work,
}

/// A text's size, its block and style as they are: wrapped at `wrap` or on
/// one line. What layout measures it by, on whichever thread (`apart`:
/// not through the block's kept lines, shared with other elements).
pub(crate) fn text_size_of(block: Option<&TextBlock>, style: ResolvedText, wrap: Option<craft_layout::Lu>, apart: bool) -> Xy<craft_layout::Lu> {
    let Some(block) = block else { return Xy::new(craft_layout::Lu::ZERO, craft_layout::Lu::ZERO) };
    let measure = |wrap: Option<f32>| if apart { block.measure_apart(wrap) } else { block.measure(wrap) };
    // `text_fit`: one line, as wide as the box allows, its height
    // shrunk with the font.
    if style.fit {
        let (width, height) = measure(None);
        return match wrap {
            Some(limit) if width > crate::math::px(limit) && width > 0.0 => Xy::new(limit, crate::math::lu(height * (crate::math::px(limit) / width).max(0.05))),
            _ => Xy::new(crate::math::lu(width), crate::math::lu(height)),
        };
    }
    let (width, height) = measure(wrap.map(crate::math::px));
    // A clamp shows at most its lines.
    let shown = style.shown_lines(libm::roundf(height / block.format.line_height) as usize).0;
    Xy::new(crate::math::lu(width), if shown == 0 { crate::math::lu(height) } else { crate::math::lu(shown as f32 * block.format.line_height) })
}

/// A text's min-content width, its block and style as they are: a line
/// that does not wrap stays whole, and wrapping text keeps its longest word
/// (CSS's min-content).
pub(crate) fn text_min_width_of(block: Option<&TextBlock>, style: ResolvedText, apart: bool) -> craft_layout::Lu {
    let Some(block) = block else { return craft_layout::Lu::ZERO };
    if style.fit {
        // A fitting text shrinks to whatever room it gets.
        craft_layout::Lu::ZERO
    } else if style.no_wrap {
        crate::math::lu(if apart { block.measure_apart(None) } else { block.measure(None) }.0)
    } else {
        crate::math::lu(block.min_content_width())
    }
}
