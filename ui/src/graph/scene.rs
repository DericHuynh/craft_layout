//! The element tree in the reactive graph (`scene/README.md`, step 3;
//! docs/history/FAMILIES_UI.md, stage L): the element store's links, own styles and
//! text, kept in a [`craft_scene::Scene`]: columns over the store's space,
//! owned by the store (`Elements::scene`), so layout is stages over element
//! columns.
//!
//! The store writes each edit through as it makes it (`linked`,
//! `unlinked`, `restyled`, `content`): an element added or moved is put
//! under its parent before its next sibling, a removed one goes with its
//! subtree, a changed own style or text is set. Nothing is queued: a pass
//! borrows the scene out of the store (laying out measures texts there)
//! and reads its columns as they stand (`pass`); an edit made while it is
//! lent marks it to be built again.
//!
//! The scene is craft_ui's only layout: it lays out with craft_flat, and
//! with craft_layout inside the scene where an element uses what
//! craft_flat lacks (`Grammar::refused`). The store keeps no solver.

use super::{El, Elements, Graph};
use crate::alloc_prelude::*;
use core::cell::RefCell;
use craft_layout::{LayoutParams, Lu, Xy, XyRect};
use craft_scene::{Grammar, Scene};

/// craft_ui's layout as a scene's style language, at the parameter level:
/// an element's style is the layout parameters the graph resolved for it;
/// its content is its text, measured by the graph.
pub(crate) struct Params;

/// An element's text: the element, and its text's generation (a new one
/// measures it again: `Node::text_generation`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Measured {
    el: El,
    edits: u64,
}

/// An element's style as the scene takes it: what it states of its own
/// (`super::Own`: its style, kind, scroll axes and anchor), from which the
/// scene resolves its style and layout parameters (`Resolved`). `None`
/// for a node that is not an element.
/// Shared by value (`owned`): a template's rows hold one for each site.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Styled {
    own: Option<alloc::sync::Arc<super::Own>>,
}

/// An element's style, resolved (`Grammar::Inherited`): its layout rules
/// (`Graph::layout_rules`), its text style (`Graph::resolved_text`) and its
/// layout parameters (`Graph::refresh_params`), with what its children
/// resolve theirs from (its own style, its content floor) and the window
/// (its rules and size). The equations of the store's `Rules`,
/// `TextStyle` and `refresh_params`, so the scene's projection holds what
/// the store keeps.
///
/// Held once per distinct value (`interned`): the elements of a template
/// built many times (a list's rows) resolve to a few values, which every
/// element of a site shares. The store keeps this handle itself
/// (`Node::resolved`): parameters, text style, direction and content floor
/// are read through it, not copied.
#[derive(Clone, Debug)]
pub(crate) struct Resolved(alloc::sync::Arc<Values>);

impl core::ops::Deref for Resolved {
    type Target = Values;
    fn deref(&self) -> &Values { &self.0 }
}

impl PartialEq for Resolved {
    fn eq(&self, other: &Self) -> bool { alloc::sync::Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0 }
}

/// What [`Resolved`] holds.
#[derive(Clone, Debug)]
pub(crate) struct Values {
    window: crate::style::LayoutDefaults,
    rules: super::RulesNode,
    pub(crate) text: crate::style::ResolvedText,
    /// Its own style, which its children's parameters read.
    style: Option<alloc::sync::Arc<crate::style::Style>>,
    pub(crate) params: alloc::sync::Arc<LayoutParams>,
    pub(crate) floor: crate::style::ContentFloor,
}

impl PartialEq for Values {
    fn eq(&self, other: &Self) -> bool {
        let style = match (&self.style, &other.style) {
            (Some(a), Some(b)) => alloc::sync::Arc::ptr_eq(a, b) || **a == **b,
            (None, None) => true,
            _ => false,
        };
        self.floor == other.floor && self.window == other.window && self.rules == other.rules && self.text == other.text && style
            && (alloc::sync::Arc::ptr_eq(&self.params, &other.params) || *self.params == *other.params)
    }
}

impl Resolved {
    /// What the root inherits under the window's rules `window`.
    fn above_root(window: crate::style::LayoutDefaults) -> Self {
        Resolved(alloc::sync::Arc::new(Values {
            window, rules: super::RulesNode::above_root(window), text: crate::style::ResolvedText::default(),
            style: None, params: alloc::sync::Arc::new(LayoutParams::DEFAULT), floor: crate::style::ContentFloor::None,
        }))
    }

    /// Its layout rules (`Graph::layout_rules`).
    pub(crate) fn layout_rules(&self) -> crate::style::LayoutDefaults { self.rules.rules }
}

crate::local::ui_local! {
    /// Parameters lately made, most recent first: elements built alike
    /// share one (a kilobyte each), as the store's `ParamsTable` shares
    /// them. Per thread: resolve's steps may run on the pool.
    static PARAMS: RefCell<Vec<alloc::sync::Arc<LayoutParams>>> = RefCell::new(Vec::new());
    /// Resolved values lately made, most recent first (`interned`).
    static RESOLVED: RefCell<Vec<Resolved>> = RefCell::new(Vec::new());
    /// Own styles lately taken, most recent first (`owned`).
    static OWNS: RefCell<Vec<alloc::sync::Arc<super::Own>>> = RefCell::new(Vec::new());
}

/// Values kept to share, at most: more than a list row's elements, so a
/// row's sites find theirs as the next row is built.
const KEPT: usize = 64;

/// The one of `kept` (values lately made) that holds `value`, moved to
/// the front; else `value` made into one, put in front.
fn share<V, T: Clone>(kept: &mut Vec<T>, value: V, holds: impl Fn(&T, &V) -> bool, make: impl FnOnce(V) -> T) -> T {
    if let Some(i) = kept.iter().position(|t| holds(t, &value)) {
        let found = kept[i].clone();
        if i > 0 { kept[..=i].rotate_right(1); }
        return found;
    }
    let made = make(value);
    if kept.len() == KEPT { kept.pop(); }
    kept.insert(0, made.clone());
    made
}

/// `params`, shared with an equal one lately made (the store's and the
/// scene's).
pub(crate) fn shared(params: LayoutParams) -> alloc::sync::Arc<LayoutParams> {
    PARAMS.with(|kept| share(&mut kept.borrow_mut(), params, |p, v| **p == *v, alloc::sync::Arc::new))
}

/// `own`, shared with an equal one lately taken.
fn owned(own: super::Own) -> alloc::sync::Arc<super::Own> {
    // Styles are interned (`Styles::intern`), and a kept one is alive, so an
    // equal style is the same one: compared by address, a miss costs only
    // a new record, where comparing whole styles cost each lookup up to
    // `KEPT` style comparisons.
    OWNS.with(|kept| share(&mut kept.borrow_mut(), own, |o, v| {
        o.kind == v.kind && o.scroll == v.scroll && o.anchor == v.anchor && o.viewport == v.viewport && alloc::sync::Arc::ptr_eq(&o.style, &v.style)
    }, alloc::sync::Arc::new))
}

/// `values` resolved, shared with an equal value lately made.
fn interned(values: Values) -> Resolved {
    RESOLVED.with(|kept| share(&mut kept.borrow_mut(), values, |r, v| *r.0 == *v, |v| Resolved(alloc::sync::Arc::new(v))))
}

impl Grammar for Params {
    type Style = Styled;
    type Content = Measured;
    type Inherited = Resolved;
    fn step(&self, passed: &Resolved, style: &Styled) -> Resolved {
        let own = style.own.as_deref();
        let rules = super::rules_step(passed.window, own.map(super::Own::rules), &passed.rules);
        let Some(own) = own else {
            return interned(Values { window: passed.window, rules, text: crate::style::ResolvedText::default(), style: None, params: shared(LayoutParams::DEFAULT), floor: crate::style::ContentFloor::None });
        };
        let text = own.style.text.inherit(&passed.text);
        let fits = |p: &LayoutParams| [crate::style::content_sized(p, craft_layout::Axis::X), crate::style::content_sized(p, craft_layout::Axis::Y)];
        let context = crate::style::ParamsContext {
            kind: own.kind, viewport: own.viewport.unwrap_or(Xy::new(0.0, 0.0)), hidden: false,
            no_wrap: own.kind == crate::style::NodeKind::Text && text.no_wrap,
            parent_fit: if passed.style.is_some() { fits(&passed.params) } else { [false; 2] },
            parent_floor: passed.floor, defaults: rules.rules, scroll: own.scroll,
        };
        let mut params = crate::style::layout_params(&own.style, passed.style.as_deref(), &context);
        let floor = crate::style::content_floor(&params);
        if let Some((x, y)) = own.anchor {
            use craft_layout::{Anchor, Pos, Size};
            params.item.free_placement = true;
            params.item.position = Xy::new(Pos::Pixels(crate::math::lu(x)), Pos::Pixels(crate::math::lu(y)));
            params.item.anchor = Xy::new(Anchor::Start, Anchor::Start);
            if params.rules.size.x == Size::Fill { params.rules.size.x = Size::FitContent; }
            if params.rules.size.y == Size::Fill { params.rules.size.y = Size::FitContent; }
        }
        interned(Values { window: passed.window, rules, text, style: Some(own.style.clone()), params: shared(params), floor })
    }

    fn params<'a>(&self, _: &'a Styled, _: Option<&Measured>, resolved: &'a Resolved) -> craft_scene::Lent<'a> {
        craft_scene::Lent::Borrowed(&resolved.params)
    }

    fn flat(&self) -> bool { true }

    /// Interned (`shared`): craft_flat's glue finds a declaration by it.
    fn shared_params(&self, resolved: &Resolved) -> Option<alloc::sync::Arc<LayoutParams>> { Some(resolved.params.clone()) }

    /// A long list's rows moved alike are shifted by runs: the store and
    /// paint take the shifts (`Live::bounds_changes`).
    fn shifts(&self) -> bool { true }

    /// Why craft_flat cannot carry it beyond its parameters (what the store
    /// keeps outside them): gap rules a grid paints from its tracks, text
    /// that fits its room.
    fn refused(&self, style: &Styled, _: Option<&Measured>, resolved: &Resolved, params: &LayoutParams) -> Option<alloc::string::String> {
        let own = style.own.as_deref()?;
        let text = params.measure.text != craft_layout::TextContent::None;
        if own.style.gap_rules.iter().any(Option::is_some) && matches!(params.layout.arrangement, craft_layout::ChildrenLayout::Grid { .. }) {
            Some("gap rules in a grid (painted from craft_layout's tracks)".into())
        } else if text && own.kind == crate::style::NodeKind::Text && resolved.text.fit {
            Some("text that fits its room".into())
        } else {
            None
        }
    }

    fn wraps(&self, _: &Measured, resolved: &Resolved) -> bool { wraps(resolved) }

    fn measure(&self, content: &Measured, _: &Resolved, wrap: Option<Lu>) -> Xy<Lu> {
        super::peek(|g| g.tree.context(content.el).map(|node| node.text_size(wrap))).flatten().unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
    }

    fn measure_next(&self, content: &Measured, _: &Resolved, wrap: Lu) -> Option<(Xy<Lu>, Option<Lu>)> {
        super::peek(|g| g.tree.context(content.el).and_then(|node| node.text_size_next(wrap))).flatten()
    }

    fn measurer(&self, content: &Measured, resolved: &Resolved) -> Option<(craft_flat::Measurer, u64)> {
        // (A text that fits its room is refused: `refused`.)
        let wraps = wraps(resolved);
        // The text as it is now, for any thread to measure: its generation
        // (`edits`, the key) moves with its block and its style.
        let text = super::peek(|g| g.tree.context(content.el).map(|node| (node.shared_block(), node.text_style()))).flatten();
        let measure: craft_flat::Measurer = match text {
            // A plain text's block measures it as it is: no measure made.
            Some((Some(block), style)) if wraps && plain(&style) => block,
            Some((block, style)) => alloc::sync::Arc::new(TextMeasure { block, style, wraps }),
            None => alloc::sync::Arc::new(UiMeasure(*content, wraps)),
        };
        Some((measure, content.edits ^ (u64::from(wraps) << 63)))
    }

    fn min_width(&self, content: &Measured, _: &Resolved) -> Lu {
        super::peek(|g| g.tree.context(content.el).map(|node| node.text_min_width())).flatten().unwrap_or(Lu::ZERO)
    }
}

/// Whether an element's text wraps: unless it is text that does not.
fn wraps(resolved: &Resolved) -> bool {
    !(resolved.params.measure.text != craft_layout::TextContent::None && resolved.text.no_wrap)
}

/// Whether a text's style changes nothing of its block's size: it neither
/// fits its box, nor is clamped, nor keeps to one line.
fn plain(style: &crate::style::ResolvedText) -> bool {
    !style.fit && !style.ellipsis && style.line_clamp == 0 && !style.no_wrap
}

/// A plain text's block, measured as it is (`plain`): its size at a wrap,
/// and its longest word.
impl craft_flat::Measure for crate::text::TextBlock {
    fn measure(&self, wrap: Option<craft_flat::Len>) -> (craft_flat::Len, craft_flat::Len) {
        let size = super::text_size_of(Some(self), crate::style::ResolvedText::default(), wrap.map(Lu::from_units), true);
        (size.x.units(), size.y.units())
    }

    fn min_width(&self) -> craft_flat::Len {
        super::text_min_width_of(Some(self), crate::style::ResolvedText::default(), true).units()
    }
}

/// A text's block and style, as they were when its measure was made, and
/// whether it wraps: measured on whichever thread a solve asks it on.
struct TextMeasure { block: Option<alloc::sync::Arc<crate::text::TextBlock>>, style: crate::style::ResolvedText, wraps: bool }

impl craft_flat::Measure for TextMeasure {
    fn measure(&self, wrap: Option<craft_flat::Len>) -> (craft_flat::Len, craft_flat::Len) {
        let size = super::text_size_of(self.block.as_deref(), self.style, if self.wraps { wrap.map(Lu::from_units) } else { None }, true);
        (size.x.units(), size.y.units())
    }

    fn min_width(&self) -> craft_flat::Len {
        super::text_min_width_of(self.block.as_deref(), self.style, true).units()
    }
}

/// A text measured by the graph as craft_flat's solve asks, and whether it
/// wraps: where the graph could not be read when the measure was made.
struct UiMeasure(Measured, bool);

impl craft_flat::Measure for UiMeasure {
    fn measure(&self, wrap: Option<craft_flat::Len>) -> (craft_flat::Len, craft_flat::Len) {
        let size = Params.measure(&self.0, &Resolved::above_root(crate::style::LayoutDefaults::default()), if self.1 { wrap.map(Lu::from_units) } else { None });
        (size.x.units(), size.y.units())
    }

    fn min_width(&self) -> craft_flat::Len {
        Params.min_width(&self.0, &Resolved::above_root(crate::style::LayoutDefaults::default())).units()
    }

    /// The text is the graph's, kept in this thread's state.
    fn any_thread(&self) -> bool { false }
}

type UiScene = Scene<Params>;

/// A store element's scene element: its slot's number. The store reuses a
/// slot only once the scene has laid out its last element's removal
/// (`Elements::release_retired`), so a number names one element between
/// two layouts.
fn sid(el: El) -> craft_scene::El { craft_scene::El::from_index(el.slot_index() as u32) }

/// The scene beside the store: its columns over the store's space. The
/// store owns it (`Elements::scene`) and lends it to each pass.
pub(crate) struct Live {
    scene: UiScene,
    /// The window's size, in logical pixels, as an element's own style
    /// reads it (`super::Own::viewport`).
    viewport: Xy<f32>,
    /// Elements added, moved or removed since the last pass: the content
    /// around them changed (a scroll's extent), even where no rectangle
    /// that stays moved.
    relinked: bool,
    /// Elements taken off but not yet out of their parents' lists: removed
    /// together (`Scene::remove_all`), one rewrite of a list for the many
    /// rows a filter drops, before anything reads the lists.
    gone: Vec<craft_scene::El>,
    /// An edit it could not place (a parent it lacks): the next pass
    /// builds it again from the store.
    stale: bool,
}

/// `el`'s own style as the scene takes it.
fn styled(tree: &Elements, el: El, viewport: Xy<f32>) -> Styled {
    Styled { own: tree.context(el).map(|data| owned(super::Own::of(data, viewport))) }
}

/// `el`'s text as the scene takes it.
fn measured(tree: &Elements, el: El) -> Measured {
    Measured { el, edits: tree.context(el).map_or(0, |node| node.text_generation()) }
}

impl Live {
    /// The whole store's scene, parents first and each list in order.
    fn build(g: &Graph) -> Live {
        threads_from_env();
        let tree = &g.tree;
        let root = tree.root();
        let window = Xy::new(crate::math::lu(g.viewport.x), crate::math::lu(g.viewport.y));
        // Over the store's space: the store links, the scene reads.
        let mut scene = UiScene::shared(Params, styled(tree, root, g.viewport), Resolved::above_root(g.layout_defaults), window, tree.space().clone(), tree.rects().clone());
        debug_assert_eq!(sid(root), scene.root(), "the store's root is its first slot");
        let mut stack: Vec<(El, craft_scene::El)> = tree.children(root).collect::<Vec<_>>().into_iter().rev().map(|c| (c, scene.root())).collect();
        while let Some((el, p)) = stack.pop() {
            let kids: Vec<El> = tree.children(el).collect();
            let s = sid(el);
            scene.insert_as(s, p, None, styled(tree, el, g.viewport), Some(measured(tree, el)));
            stack.extend(kids.into_iter().rev().map(|c| (c, s)));
        }
        Live { scene, viewport: g.viewport, relinked: true, gone: Vec::new(), stale: false }
    }

    /// Puts `el` where the store has it: under its parent, before its next
    /// sibling; added (alone, as the store adds) or moved (with its
    /// subtree).
    fn link(&mut self, tree: &Elements, el: El) {
        self.flush_gone();
        let Some(parent) = tree.parent(el) else { return };
        let p = sid(parent);
        if !self.has(p) { self.stale = true; return }
        self.relinked = true;
        let me = Some(sid(el)).filter(|&s| self.has(s));
        // Before its next sibling, as the store has it (the space's links:
        // no list searched).
        let before = tree.next_sibling(el).map(sid).filter(|&b| self.has(b) && self.scene.parent(b) == Some(p));
        match me {
            Some(s) => self.scene.move_before(s, p, before),
            None => self.scene.insert_as(sid(el), p, before, styled(tree, el, self.viewport), Some(measured(tree, el))),
        }
    }

    /// Takes `el` and its subtree off.
    fn unlink(&mut self, el: El) {
        let s = sid(el);
        if !self.has(s) { return; }
        self.relinked = true;
        self.gone.push(s);
    }

    /// Whether scene element `s` is in the scene.
    fn has(&self, s: craft_scene::El) -> bool { self.scene.has(s) }

    /// Every element of the scene.
    fn all(&self) -> Vec<craft_scene::El> { self.scene.elements().collect() }

    /// Takes the elements unlinked since out of the scene, together.
    fn flush_gone(&mut self) {
        if self.gone.is_empty() { return; }
        let gone = core::mem::take(&mut self.gone);
        self.scene.remove_all(&gone);
    }

    /// The window's inputs, as the store has them.
    fn inputs(&mut self, window: Xy<Lu>, scale: Option<craft_layout::PixelScale>, defaults: crate::style::LayoutDefaults) {
        self.scene.set_window(window);
        self.scene.set_scale(scale);
        if self.scene.root_value().window != defaults { self.scene.set_root_value(Resolved::above_root(defaults)); }
    }

    /// The resolved styles that changed since the last pass, by scene
    /// element (a store slot).
    fn resolved_changes(&mut self) -> Vec<(craft_scene::El, Resolved)> {
        let keys = self.scene.take_resolved_changes();
        keys.into_iter().filter_map(|s| Some((s, self.scene.resolved_of(s)?.clone()))).collect()
    }

    /// The rectangles that changed since the last pass (laid out now),
    /// each from its parent's corner as the scene keeps it, with what it
    /// was: a subtree that moved is its root's change alone. With them,
    /// the rows the layout shifted together: each first and how far it and
    /// every later sibling moved (by their runs' shifts).
    fn bounds_changes(&mut self) -> (Vec<(craft_scene::El, (Option<XyRect>, XyRect))>, Vec<(craft_scene::El, super::elements::Off)>) {
        self.scene.lay_out();
        let rects = self.scene.rects().clone();
        let befores = rects.take_befores();
        // Each slot once, with what it was before them all, in the order
        // first written (the walk's: siblings in order).
        let mut seen = hashbrown::HashSet::with_capacity(befores.len());
        let changed = befores.iter().copied().filter(|(s, _)| seen.insert(*s)).filter_map(|(s, old)| {
            let el = craft_scene::El::from_index(s);
            if !self.has(el) { return None; }
            Some((el, (old, rects.get(s)?)))
        }).collect();
        let shifted = self.scene.take_shifted().into_iter().filter(|(s, _)| self.has(*s)).map(|(s, d)| (s, super::elements::Off(d.x, d.y))).collect();
        (changed, shifted)
    }
}

/// An edit through to the store's scene, if it has one; one finding it
/// lent to a pass leaves it to be built again.
fn edit(tree: &mut Elements, f: impl FnOnce(&mut Live, &Elements)) {
    let Some(mut live) = tree.scene.take() else {
        if tree.scene_lent { tree.scene_stale = true; }
        return;
    };
    f(&mut live, tree);
    tree.scene = Some(live);
}

/// The store put `el` (new, or moved with its subtree) where it now is.
pub(crate) fn linked(tree: &mut Elements, el: El) { edit(tree, |l, tree| l.link(tree, el)); }

/// The store removed `el` and its subtree.
pub(crate) fn unlinked(tree: &mut Elements, el: El) { edit(tree, |l, _| l.unlink(el)); }

/// `el`'s own style (its style, kind, scroll axes, anchor) changed.
pub(crate) fn restyled(tree: &mut Elements, el: El) {
    edit(tree, |l, tree| { let s = sid(el); if l.has(s) { let st = styled(tree, el, l.viewport); l.scene.set_style(s, st); } });
}

/// `el`'s text changed.
pub(crate) fn content(tree: &mut Elements, el: El) {
    edit(tree, |l, tree| { let s = sid(el); if l.has(s) { l.scene.set_content(s, Some(measured(tree, el))); } });
}

/// The window's size, for the own styles that read it: set before they
/// are restyled.
pub(crate) fn viewport(tree: &mut Elements, size: Xy<f32>) { edit(tree, |l, _| l.viewport = size); }

/// The scene, built from the store where it is missing or stale.
fn ensure() -> Option<()> {
    super::with(|g| {
        let tree = &g.tree;
        if tree.scene_stale || tree.scene.as_ref().is_none_or(|l| l.stale) {
            let live = Live::build(g);
            g.tree.scene = Some(alloc::boxed::Box::new(live));
            g.tree.scene_stale = false;
        }
    })
}

/// `f` on the store's scene, lent out of the store's borrow (laying out
/// measures texts in the store); `None` without one.
fn with_live<R>(f: impl FnOnce(&mut Live) -> R) -> Option<R> {
    let mut live = super::with(|g| { let live = g.tree.scene.take()?; g.tree.scene_lent = true; Some(live) }).flatten()?;
    live.flush_gone();
    let out = f(&mut live);
    super::with(|g| { g.tree.scene = Some(live); g.tree.scene_lent = false; });
    Some(out)
}

/// Whether an edit missed the scene since it was built.
fn stale() -> bool {
    super::with(|g| g.tree.scene_stale || g.tree.scene.as_ref().is_some_and(|l| l.stale)).unwrap_or(false)
}

/// A layout pass by the scene: its families read as the store's edits
/// left them, and the rectangles that changed. `None` without a store.
pub(crate) fn pass(window: Xy<Lu>) -> Option<super::Laid> {
    // Texts queued since the last pass, shaped before layout measures them.
    { let _s = crate::stages::span("scene.shape"); super::with(|g| g.flush_texts()); }
    { let _s = crate::stages::span("scene.ensure"); ensure()?; }
    let (scale, defaults) = super::with(|g| (g.pixel_scale, g.layout_defaults))?;
    // The styles the edits changed, resolved: the store takes its copies
    // (texts shaped in them, parameters, floors, directions); the texts it
    // shaped again reach the scene (`content`) before layout measures them.
    let s_in = crate::stages::span("scene.style");
    let (changed, relinked) = with_live(|l| { l.inputs(window, scale, defaults); (l.resolved_changes(), core::mem::take(&mut l.relinked)) })?;
    if relinked { super::with(|g| g.geometry_changed()); }
    drop(s_in);
    let s_take = crate::stages::span("scene.take_resolved");
    if !changed.is_empty() {
        super::with(|g| {
            let changed = store_els(g, changed);
            for (el, _) in &changed { g.touched().note(el.slot_index() as u32); }
            g.take_resolved(changed)
        });
    }
    // An edit that found the scene busy: built again, read whole.
    if stale() {
        ensure()?;
        with_live(|l| { l.inputs(window, scale, defaults); l.resolved_changes() });
        super::with(|g| { let t = g.touched(); t.all = t.watched; });
    }
    drop(s_take);
    check_resolved();
    let s_lay = crate::stages::span("scene.lay_out");
    let (rects, shifted) = with_live(Live::bounds_changes)?;
    drop(s_lay);
    let _s = crate::stages::span("scene.store_els");
    // The scene has laid out the removals so far: their slots may be
    // numbers of new elements.
    let laid = super::with(|g| {
        g.tree.release_retired();
        let laid: super::Laid = (store_els(g, rects), store_els(g, shifted));
        // What geometry's readers hear of (`Touched`).
        if g.touched().watched {
            for (el, _) in &laid.0 { g.touched().note(el.slot_index() as u32); }
            for (el, _) in &laid.1 { if let Some(p) = g.tree.parent(*el) { g.touched().note_shift(p.slot_index() as u32); } }
        }
        laid
    })?;
    #[cfg(feature = "std")]
    report();
    check_layout();
    Some(laid)
}

/// The store's elements of `pairs`' scene elements.
fn store_els<T>(g: &Graph, pairs: Vec<(craft_scene::El, T)>) -> Vec<(El, T)> {
    pairs.into_iter().filter_map(|(s, t)| Some((g.tree.at(s.index())?, t))).collect()
}

/// The scene's threads: `CRAFT_THREADS` (0 or unset: one per core; 1:
/// this thread alone) and, for tests, `CRAFT_PAR_LEAST` (the fewest items
/// a thread takes).
fn threads_from_env() {
    #[cfg(feature = "std")]
    {
        let var = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok());
        if let Some(n) = var("CRAFT_THREADS") { craft_scene::set_threads(n); }
        if let Some(n) = var("CRAFT_PAR_LEAST") { craft_scene::__set_least(n); }
    }
}

/// With `CRAFT_SCENE_STYLE=check` (a std build): every element's resolved
/// style in the scene equals what the store's caches resolve for it
/// (a mismatch panics, naming the element).
fn check_resolved() {
    #[cfg(feature = "std")]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var("CRAFT_SCENE_STYLE").as_deref() == Ok("check")) { return; }
        let Some(pairs) = with_live(|l| l.all().into_iter().map(|s| (s, l.scene.style_of(s).cloned())).collect::<Vec<_>>()) else { return };
        super::with(|g| {
            let mut resolve = g.style_resolver();
            for (s, resolved) in pairs {
                let Some(el) = g.tree.at(s.index()) else { continue };
                if !g.tree.contains(el) || g.data(el).is_none() { continue; }
                let Some(resolved) = resolved else { panic!("the scene resolved no style for {el:?}") };
                let (rules, text) = resolve(el);
                assert_eq!(resolved.layout_rules(), rules, "the scene's layout rules for {el:?} differ from the store's");
                assert_eq!(resolved.text, text, "the scene's text style for {el:?} differs from the store's");
            }
        });
    }
}

/// With `CRAFT_SCENE_STYLE=check` (a std build), layout too: every
/// element's rectangle after this incremental pass equals the rectangle a
/// fresh scene of the same styles, contents, window and scale lays out
/// from nothing (a mismatch panics, naming the element). The pipeline
/// theorem (`proofs/pipeline.rs`) takes the engine's layout to be the UI's
/// for its values; no proof covers the running engine (craft_flat), so this
/// is where that premise is checked.
fn check_layout() {
    #[cfg(feature = "std")]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var("CRAFT_SCENE_STYLE").as_deref() == Ok("check")) { return; }
        with_live(|l| {
            let live = &mut l.scene;
            let root = live.root();
            let Some(style) = live.style(root).cloned() else { return };
            let mut fresh = Scene::new(Params, style, live.root_value().clone(), live.window());
            fresh.set_scale(live.scale());
            fresh.set_content(root, live.content(root).cloned());
            let mut pairs = vec![(root, root)];
            let mut map = hashbrown::HashMap::new();
            map.insert(root, root);
            for el in live.preorder() {
                if el == root { continue; }
                let Some(parent) = live.parent(el).and_then(|p| map.get(&p).copied()) else { continue };
                let Some(style) = live.style(el).cloned() else { continue };
                let new = fresh.add(parent, style, live.content(el).cloned());
                map.insert(el, new);
                pairs.push((el, new));
            }
            // An element a fresh layout does not place (hidden) may keep its
            // last rectangle: paint and hit testing skip it.
            for (el, new) in pairs {
                let Some(now) = fresh.local_bounds_of(new) else { continue };
                let was = live.local_bounds_of(el);
                assert_eq!(was, Some(now), "the incremental layout of scene element {el:?} differs from a fresh layout");
            }
        });
    }
}

/// With `CRAFT_FLAT_REPORT` set, which engine laid the pass out: craft_flat,
/// or craft_layout with the elements craft_flat refused and why.
#[cfg(feature = "std")]
fn report() {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("CRAFT_FLAT_REPORT").is_some()) { return; }
    with_live(|l| {
        let st = &l.scene;
        if st.flat_laid_out() { std::eprintln!("flat: laid out"); return; }
        let uncarried = st.flat_uncarried();
        let mut reasons = std::collections::BTreeMap::<String, usize>::new();
        for (_, r) in &uncarried { *reasons.entry(r.clone()).or_default() += 1; }
        std::eprintln!("flat: craft_layout for {} refused: {reasons:?}", uncarried.len());
    });
}

/// The grid `el` lays its children out in, as the scene's last layout
/// says (where the scene lays the store out).
pub(crate) fn grid_geometry(tree: &Elements, el: El) -> Option<craft_layout::GridGeometry> {
    tree.scene.as_ref().and_then(|l| { let s = sid(el); if l.has(s) { l.scene.grid_geometry(s) } else { None } })
}

/// The cell grid child `el` was placed in, `[column, row]`, as the
/// scene's last layout says.
pub(crate) fn grid_cell(tree: &Elements, el: El) -> Option<[u32; 2]> {
    tree.scene.as_ref().and_then(|l| { let s = sid(el); if l.has(s) { l.scene.grid_cell(s) } else { None } })
}

