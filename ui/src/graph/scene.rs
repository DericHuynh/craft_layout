//! The element tree in the reactive graph (`scene/README.md`, step 3;
//! FAMILIES_UI.md, stage L): the element store's links, own styles and
//! text, kept in a [`craft_scene::Scene`] with a context of its own beside
//! the store, so layout is a projection over element families.
//!
//! The store writes each edit through as it makes it (`linked`,
//! `unlinked`, `restyled`, `content`): an element added or moved is put
//! under its parent before its next sibling, a removed one goes with its
//! subtree, a changed own style or text is set. Nothing is queued: a pass
//! reads the scene's families as they stand (`pass`). The scene's
//! context is its own, so a write never waits for the UI's root.
//!
//! While the graph's own solve still paints, the scene is an oracle:
//! `CRAFT_SCENE=1` turns it on (`CRAFT_SCENE_DEBUG=1` also prints what
//! each pass compared), and each pass checks that every rectangle the
//! scene laid out equals the store's (a mismatch panics, naming the
//! element).

use super::{El, Elements, Graph};
use crate::alloc_prelude::*;
use core::cell::{Cell, RefCell};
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
#[derive(Clone, Debug)]
pub(crate) struct Styled {
    own: Option<alloc::sync::Arc<super::Own>>,
}

impl PartialEq for Styled {
    fn eq(&self, other: &Self) -> bool {
        match (&self.own, &other.own) {
            (Some(a), Some(b)) => alloc::sync::Arc::ptr_eq(a, b) || **a == **b,
            (None, None) => true,
            _ => false,
        }
    }
}

/// An element's style, resolved (`Grammar::Inherited`): its layout rules
/// (`Graph::layout_rules`), its text style (`Graph::resolved_text`) and its
/// layout parameters (`Graph::refresh_params`), with what its children
/// resolve theirs from (its own style, its content floor) and the window
/// (its rules and size). The equations of the store's `Rules`,
/// `TextStyle` and `refresh_params`, so the scene's projection holds what
/// the store keeps.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Resolved {
    window: crate::style::LayoutDefaults,
    rules: super::RulesNode,
    pub(crate) text: crate::style::ResolvedText,
    /// Its own style, which its children's parameters read.
    style: Option<alloc::sync::Arc<crate::style::Style>>,
    pub(crate) params: alloc::sync::Arc<LayoutParams>,
    pub(crate) floor: crate::style::ContentFloor,
}

impl Resolved {
    /// What the root inherits under the window's rules `window`.
    fn above_root(window: crate::style::LayoutDefaults) -> Self {
        Resolved {
            window, rules: super::RulesNode::above_root(window), text: crate::style::ResolvedText::default(),
            style: None, params: alloc::sync::Arc::new(LayoutParams::DEFAULT), floor: crate::style::ContentFloor::None,
        }
    }

    /// Its layout rules (`Graph::layout_rules`).
    pub(crate) fn layout_rules(&self) -> crate::style::LayoutDefaults { self.rules.rules }
}

crate::local::ui_local! {
    /// Parameters lately made, most recent first: elements built alike
    /// share one (a kilobyte each), as the store's `ParamsTable` shares
    /// them. Per thread: resolve's steps may run on the pool.
    static PARAMS: RefCell<Vec<alloc::sync::Arc<LayoutParams>>> = RefCell::new(Vec::new());
}

/// `params`, shared with an equal one lately made.
fn shared(params: LayoutParams) -> alloc::sync::Arc<LayoutParams> {
    /// Parameters kept to share, at most.
    const KEPT: usize = 32;
    PARAMS.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some(i) = kept.iter().position(|p| **p == params) {
            let found = kept[i].clone();
            if i > 0 { kept[..=i].rotate_right(1); }
            return found;
        }
        let made = alloc::sync::Arc::new(params);
        if kept.len() == KEPT { kept.pop(); }
        kept.insert(0, made.clone());
        made
    })
}

impl Grammar for Params {
    type Style = Styled;
    type Content = Measured;
    type Inherited = Resolved;
    fn step(&self, passed: &Resolved, style: &Styled) -> Resolved {
        let own = style.own.as_deref();
        let rules = super::rules_step(passed.window, own.map(super::Own::rules), &passed.rules);
        let Some(own) = own else {
            return Resolved { rules, text: crate::style::ResolvedText::default(), style: None, params: shared(LayoutParams::DEFAULT), floor: crate::style::ContentFloor::None, ..passed.clone() };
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
        Resolved { window: passed.window, rules, text, style: Some(own.style.clone()), params: shared(params), floor }
    }

    fn params<'a>(&self, _: &'a Styled, _: Option<&Measured>, resolved: &'a Resolved) -> craft_scene::Lent<'a> {
        craft_scene::Lent::Borrowed(&resolved.params)
    }

    fn flat(&self) -> bool { flat_in_scene() }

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

    fn measurer(&self, content: &Measured, resolved: &Resolved) -> Option<(alloc::rc::Rc<dyn craft_flat::Measure>, u64)> {
        // (A text that fits its room is refused: `refused`.)
        let wraps = wraps(resolved);
        Some((alloc::rc::Rc::new(UiMeasure(*content, wraps)), content.edits ^ (u64::from(wraps) << 63)))
    }

    fn min_width(&self, content: &Measured, _: &Resolved) -> Lu {
        super::peek(|g| g.tree.context(content.el).map(|node| node.text_min_width())).flatten().unwrap_or(Lu::ZERO)
    }
}

/// Whether an element's text wraps: unless it is text that does not.
fn wraps(resolved: &Resolved) -> bool {
    !(resolved.params.measure.text != craft_layout::TextContent::None && resolved.text.no_wrap)
}

/// A text measured by the graph as craft_flat's solve asks, and whether it
/// wraps.
struct UiMeasure(Measured, bool);

impl craft_flat::Measure for UiMeasure {
    fn measure(&self, wrap: Option<craft_flat::Len>) -> (craft_flat::Len, craft_flat::Len) {
        let size = Params.measure(&self.0, &Resolved::above_root(crate::style::LayoutDefaults::default()), if self.1 { wrap.map(Lu::from_units) } else { None });
        (size.x.units(), size.y.units())
    }

    fn min_width(&self) -> craft_flat::Len {
        Params.min_width(&self.0, &Resolved::above_root(crate::style::LayoutDefaults::default())).units()
    }
}

type UiScene = Scene<Params>;

/// Each mirrored element's scene element and back, by their numbers (a
/// store slot's, checked against its generation; a scene element's).
struct Links {
    scene: Vec<Option<(El, craft_scene::El)>>,
    store: Vec<Option<El>>,
}

impl Links {
    const fn new() -> Self { Links { scene: Vec::new(), store: Vec::new() } }
    fn get(&self, el: &El) -> Option<&craft_scene::El> {
        match self.scene.get(el.slot_index()) { Some(Some((e, s))) if e == el => Some(s), _ => None }
    }
    fn back(&self, s: &craft_scene::El) -> Option<&El> { self.store.get(s.index() as usize)?.as_ref() }
    fn insert(&mut self, el: El, s: craft_scene::El) {
        if let Some(old) = self.remove(&el) { self.remove_back(&old); }
        let (i, k) = (el.slot_index(), s.index() as usize);
        if self.scene.len() <= i { self.scene.resize(i + 1, None); }
        // A slot reused: its last element's link goes.
        if let Some((_, gone)) = self.scene[i].replace((el, s)) { self.remove_back(&gone); }
        if self.store.len() <= k { self.store.resize(k + 1, None); }
        self.store[k] = Some(el);
    }
    fn remove(&mut self, el: &El) -> Option<craft_scene::El> {
        let at = self.scene.get_mut(el.slot_index())?;
        if at.is_some_and(|(e, _)| e == *el) { at.take().map(|(_, s)| s) } else { None }
    }
    fn remove_back(&mut self, s: &craft_scene::El) -> Option<El> { self.store.get_mut(s.index() as usize)?.take() }
    fn iter(&self) -> impl Iterator<Item = (&El, &craft_scene::El)> + '_ { self.scene.iter().filter_map(|l| l.as_ref().map(|(e, s)| (e, s))) }
    fn clear(&mut self) { self.scene.clear(); self.store.clear(); }
}

crate::local::window_local! {
    /// The scene, once a pass has built it.
    static LIVE: RefCell<Option<Live>> = RefCell::new(None);
    /// An edit found the scene busy (a pass reading it): the next pass
    /// builds it again from the store.
    static STALE: Cell<bool> = Cell::new(false);
}

#[cfg(feature = "std")]
std::thread_local! {
    static ON: Cell<Option<bool>> = Cell::new(None);
    static ENGINE: Cell<Option<Engine>> = const { Cell::new(None) };
}

/// What lays the element store out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Engine {
    /// The store's own craft_layout solve.
    Store,
    /// craft_flat on the store (craft_layout where it lacks a feature).
    StoreFlat,
    /// The scene, the element tree in the reactive graph, with craft_layout.
    Scene,
    /// The scene with craft_flat (craft_layout where it lacks a feature).
    SceneFlat,
}

/// The engine: by the `scene-layout` and `flat-layout` features, unless
/// `CRAFT_LAYOUT` (`store`, `flat`, `scene`, `scene-flat`) names one in a
/// std build.
pub(crate) fn engine() -> Engine {
    let by_features = match (cfg!(feature = "scene-layout"), cfg!(feature = "flat-layout")) {
        (true, true) => Engine::SceneFlat,
        (true, false) => Engine::Scene,
        (false, true) => Engine::StoreFlat,
        (false, false) => Engine::Store,
    };
    #[cfg(feature = "std")]
    {
        // Read once per thread: the variable, else the features.
        ENGINE.with(|e| match e.get() {
            Some(engine) => engine,
            None => {
                let engine = match std::env::var("CRAFT_LAYOUT").as_deref() {
                    Ok("store") => Engine::Store,
                    Ok("flat") => Engine::StoreFlat,
                    Ok("scene") => Engine::Scene,
                    Ok("scene-flat") => Engine::SceneFlat,
                    _ => by_features,
                };
                e.set(Some(engine));
                engine
            }
        })
    }
    #[cfg(not(feature = "std"))]
    by_features
}

/// Picks the engine by code (`web::host::layout_engine`): before the first
/// app starts on this thread, as the engine is read once.
pub(crate) fn choose_engine(code: u32) {
    let chosen = match code {
        1 => Some(Engine::Store),
        2 => Some(Engine::StoreFlat),
        3 => Some(Engine::Scene),
        4 => Some(Engine::SceneFlat),
        _ => None,
    };
    #[cfg(feature = "std")]
    ENGINE.with(|e| e.set(chosen));
    #[cfg(not(feature = "std"))]
    let _ = chosen;
}

/// Whether the scene lays out with craft_flat where it carries the tree.
pub(crate) fn flat_in_scene() -> bool { engine() == Engine::SceneFlat }

/// Whether the scene lays the store out: its rectangles are the store's,
/// the store's own solve runs only where the scene cannot (a pass nested
/// in one holding the root).
pub(crate) fn lays_out() -> bool { matches!(engine(), Engine::Scene | Engine::SceneFlat) }

/// Whether the mirror runs (`CRAFT_SCENE=1`).
pub(crate) fn enabled() -> bool {
    #[cfg(feature = "std")]
    {
        ON.with(|on| match on.get() {
            Some(on) => on,
            None => {
                let enabled = std::env::var("CRAFT_SCENE").is_ok_and(|v| v == "1");
                on.set(Some(enabled));
                enabled
            }
        })
    }
    #[cfg(not(feature = "std"))]
    false
}

/// The scene beside the store: its context, the scene, each element's
/// scene element, and what the last pass read up to.
struct Live {
    cx: craft_scene::Cx,
    scene: UiScene,
    links: Links,
    /// What the layout rule knows beyond rectangles (a grid's tracks).
    stats: craft_scene::SceneStats,
    /// The bounds log's count the last pass read up to.
    since: u64,
    /// The resolved styles' log count the last pass read up to.
    resolved_since: u64,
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
}

/// `el`'s own style as the scene takes it.
fn styled(tree: &Elements, el: El, viewport: Xy<f32>) -> Styled {
    Styled { own: tree.context(el).map(|data| alloc::sync::Arc::new(super::Own::of(data, viewport))) }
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
        let mut cx = craft_scene::Cx::new();
        let window = Xy::new(crate::math::lu(g.viewport.x), crate::math::lu(g.viewport.y));
        let (scene, stats) = UiScene::new(&mut cx, Params, styled(tree, root, g.viewport), Resolved::above_root(g.layout_defaults), window);
        let mut links = Links::new();
        links.insert(root, scene.root());
        let mut stack: Vec<(El, craft_scene::El)> = tree.children(root).collect::<Vec<_>>().into_iter().rev().map(|c| (c, scene.root())).collect();
        cx.transaction(|cx| {
            while let Some((el, p)) = stack.pop() {
                if let Some(params) = tree.params(el) { super::flat_census::note(el, params, tree.first_child(el).is_some()); }
                let kids: Vec<El> = tree.children(el).collect();
                let s = scene.add_expecting(cx, p, styled(tree, el, g.viewport), Some(measured(tree, el)), kids.len());
                links.insert(el, s);
                stack.extend(kids.into_iter().rev().map(|c| (c, s)));
            }
        });
        Live { cx, scene, links, stats, since: 0, resolved_since: 0, viewport: g.viewport, relinked: true, gone: Vec::new() }
    }

    /// Puts `el` where the store has it: under its parent, before its next
    /// sibling; added (alone, as the store adds) or moved (with its
    /// subtree).
    fn link(&mut self, tree: &Elements, el: El) {
        self.flush_gone();
        let Some(parent) = tree.parent(el) else { return };
        let Some(&p) = self.links.get(&parent) else { STALE.with(|s| s.set(true)); return };
        self.relinked = true;
        let me = self.links.get(&el).copied();
        // From the end: rows mount and move before what ends their list.
        let at = tree.next_sibling(el).and_then(|b| self.links.get(&b).copied()).and_then(|b| {
            self.cx.get(self.scene.children, &p).and_then(|list| {
                let at = list.iter().rposition(|&x| x == b)?;
                Some(if me.is_some_and(|me| list[..at].contains(&me)) { at - 1 } else { at })
            })
        }).unwrap_or(usize::MAX);
        match me {
            Some(s) => self.scene.move_to(&mut self.cx, s, p, at),
            None => {
                if let Some(params) = tree.params(el) { super::flat_census::note(el, params, tree.first_child(el).is_some()); }
                let s = self.scene.insert(&mut self.cx, p, at, styled(tree, el, self.viewport), Some(measured(tree, el)));
                self.links.insert(el, s);
            }
        }
    }

    /// Takes `el` and its subtree off.
    fn unlink(&mut self, el: El) {
        let Some(s) = self.links.remove(&el) else { return };
        self.relinked = true;
        self.links.remove_back(&s);
        if self.cx.get(self.scene.nodes, &s).is_none() { return; }
        let mut stack: Vec<craft_scene::El> = self.cx.get(self.scene.children, &s).cloned().unwrap_or_default();
        while let Some(at) = stack.pop() {
            if let Some(kids) = self.cx.get(self.scene.children, &at) { stack.extend(kids.iter().copied()); }
            if let Some(el) = self.links.remove_back(&at) { self.links.remove(&el); }
        }
        self.gone.push(s);
    }

    /// Takes the elements unlinked since out of the scene, together.
    fn flush_gone(&mut self) {
        if self.gone.is_empty() { return; }
        let gone = core::mem::take(&mut self.gone);
        self.scene.remove_all(&mut self.cx, &gone);
    }

    /// The window's inputs, as the store has them.
    fn inputs(&mut self, window: Xy<Lu>, scale: Option<craft_layout::PixelScale>, defaults: crate::style::LayoutDefaults) {
        let (scene, cx) = (self.scene, &mut self.cx);
        cx.transaction(|cx| {
            if cx[scene.window] != window { cx[scene.window] = window; }
            if cx[scene.scale] != scale { cx[scene.scale] = scale; }
            if cx[scene.root_value].window != defaults { cx[scene.root_value] = Resolved::above_root(defaults); }
        });
    }

    /// The resolved styles that changed since the last pass, by store
    /// element.
    fn resolved_changes(&mut self) -> Vec<(El, Resolved)> {
        let (keys, now) = self.cx.changed_since(self.scene.resolved, self.resolved_since);
        self.resolved_since = now;
        let (cx, scene, links) = (&self.cx, self.scene, &self.links);
        match keys {
            Some(keys) => keys.into_iter().filter_map(|s| Some((*links.back(&s)?, cx.get(scene.resolved, &s)?.clone()))).collect(),
            None => links.iter().filter_map(|(el, s)| Some((*el, cx.get(scene.resolved, s)?.clone()))).collect(),
        }
    }

    /// The rectangles that changed since the last pass (laid out now).
    fn bounds_changes(&mut self) -> Vec<(El, XyRect)> {
        let (keys, now) = self.cx.changed_since(self.scene.bounds, self.since);
        self.since = now;
        let (cx, scene, links) = (&self.cx, self.scene, &self.links);
        let mut corners = Default::default();
        match keys {
            Some(keys) => keys.into_iter().filter_map(|s| Some((*links.back(&s)?, scene.bounds_with(cx, s, &mut corners)?))).collect(),
            None => links.iter().filter_map(|(el, s)| Some((*el, scene.bounds_with(cx, *s, &mut corners)?))).collect(),
        }
    }
}

/// Whether the store keeps a scene: where it lays out, or checks it.
fn kept() -> bool { lays_out() || enabled() }

/// An edit through to the scene, if there is one; one finding it busy
/// leaves it to be built again.
fn edit(f: impl FnOnce(&mut Live)) {
    if !kept() { return; }
    LIVE.with(|l| match l.try_borrow_mut() {
        Ok(mut l) => if let Some(live) = l.as_mut() { f(live) },
        Err(_) => STALE.with(|s| s.set(true)),
    });
}

/// The store put `el` (new, or moved with its subtree) where it now is.
pub(crate) fn linked(tree: &Elements, el: El) { edit(|l| l.link(tree, el)); }

/// The store removed `el` and its subtree.
pub(crate) fn unlinked(el: El) { edit(|l| l.unlink(el)); }

/// `el`'s own style (its style, kind, scroll axes, anchor) changed.
pub(crate) fn restyled(tree: &Elements, el: El) {
    edit(|l| if let Some(&s) = l.links.get(&el) { let st = styled(tree, el, l.viewport); l.scene.set_style(&mut l.cx, s, st); });
}

/// `el`'s text changed.
pub(crate) fn content(tree: &Elements, el: El) {
    edit(|l| if let Some(&s) = l.links.get(&el) { l.scene.set_content(&mut l.cx, s, Some(measured(tree, el))); });
}

/// The window's size, for the own styles that read it: set before they
/// are restyled.
pub(crate) fn viewport(size: Xy<f32>) { edit(|l| l.viewport = size); }

/// The scene, built from the store where it is missing or stale.
fn ensure() -> Option<()> {
    let stale = STALE.with(|s| s.replace(false));
    let missing = LIVE.with(|l| l.borrow().is_none());
    if stale || missing {
        let live = super::with(|g| Live::build(g))?;
        LIVE.with(|l| *l.borrow_mut() = Some(live));
    }
    Some(())
}

fn with_live<R>(f: impl FnOnce(&mut Live) -> R) -> Option<R> {
    LIVE.with(|l| { let mut l = l.try_borrow_mut().ok()?; let l = l.as_mut()?; l.flush_gone(); Some(f(l)) })
}

/// After the store's solve: lays the scene out and checks every rectangle
/// against the store's.
pub(crate) fn sync() {
    if !enabled() || lays_out() { return; }
    if ensure().is_none() { return; }
    let Some((window, scale, defaults)) = super::with(|g| (Xy::new(crate::math::lu(g.viewport.x), crate::math::lu(g.viewport.y)), g.pixel_scale, g.layout_defaults)) else { return };
    let Some(checked) = with_live(|l| {
        l.inputs(window, scale, defaults);
        let (cx, scene) = (&l.cx, l.scene);
        l.links.iter().map(|(el, s)| (*el, scene.bounds_of(cx, *s))).collect::<Vec<_>>()
    }) else { return };
    super::flat_census::flush();
    super::with(|g| {
        let total = checked.len();
        let mut compared = 0;
        for (el, scene_rect) in checked {
            let Some(rect) = g.tree.layout(el) else { continue };
            compared += 1;
            let same = scene_rect.is_some_and(|s| same(&s, &rect));
            assert!(same, "the scene laid out {el:?} at {scene_rect:?}, the store at {rect:?}");
        }
        // `CRAFT_SCENE_DEBUG=1`: how much each pass checked.
        #[cfg(feature = "std")]
        if ::std::env::var("CRAFT_SCENE_DEBUG").is_ok() { ::std::eprintln!("scene: compared {compared} of {total}"); }
        let _ = (compared, total);
    });
}

fn same(a: &XyRect, b: &XyRect) -> bool {
    a.x == b.x && a.y == b.y
}

/// Forgets the scene: its root is ending, or a new store starts.
pub(crate) fn uninstall() {
    // (Its context goes after the borrow: dropping rules may reach back.)
    let live = LIVE.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.take()));
    drop(live);
    STALE.with(|s| s.set(false));
}

/// A layout pass by the scene: its families read as the store's edits
/// left them, and the rectangles that changed. `None` without a store.
pub(crate) fn pass(window: Xy<Lu>) -> Option<Vec<(El, XyRect)>> {
    ensure()?;
    let (scale, defaults) = super::with(|g| (g.pixel_scale, g.layout_defaults))?;
    // The styles the edits changed, resolved: the store takes its copies
    // (texts shaped in them, parameters, floors, directions); the texts it
    // shaped again reach the scene (`content`) before layout measures them.
    let (changed, relinked) = with_live(|l| { l.inputs(window, scale, defaults); (l.resolved_changes(), core::mem::take(&mut l.relinked)) })?;
    if relinked { super::with(|g| g.geometry_changed()); }
    if !changed.is_empty() {
        super::with(|g| g.take_resolved(changed));
    }
    // An edit that found the scene busy: built again, read whole.
    if STALE.with(|s| s.get()) { ensure()?; with_live(|l| { l.inputs(window, scale, defaults); l.resolved_changes() }); }
    check_resolved();
    let rects = with_live(Live::bounds_changes)?;
    #[cfg(feature = "std")]
    report();
    Some(rects)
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
        let Some(pairs) = with_live(|l| l.links.iter().filter_map(|(el, s)| Some((*el, l.scene.style_of(&l.cx, *s).cloned()))).collect::<Vec<_>>()) else { return };
        super::with(|g| {
            for (el, resolved) in pairs {
                if !g.tree.contains(el) || g.data(el).is_none() { continue; }
                let Some(resolved) = resolved else { panic!("the scene resolved no style for {el:?}") };
                assert_eq!(resolved.layout_rules(), g.layout_rules(el), "the scene's layout rules for {el:?} differ from the store's");
                assert_eq!(resolved.text, g.resolved_text(el), "the scene's text style for {el:?} differs from the store's");
                assert_eq!(Some(&*resolved.params), g.tree.params(el), "the scene's layout parameters for {el:?} differ from the store's");
                assert_eq!(resolved.floor, g.floor_of(el), "the scene's content floor for {el:?} differs from the store's");
            }
        });
    }
}

/// With `CRAFT_FLAT_REPORT` set, which engine laid the pass out: craft_flat,
/// or craft_layout with the elements craft_flat refused and why.
#[cfg(feature = "std")]
fn report() {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("CRAFT_FLAT_REPORT").is_some()) || !flat_in_scene() { return; }
    with_live(|l| {
        let st = &l.stats;
        if st.flat_laid_out() { std::eprintln!("flat: laid out"); return; }
        let uncarried = st.flat_uncarried();
        let mut reasons = std::collections::BTreeMap::<String, usize>::new();
        for (_, r) in &uncarried { *reasons.entry(r.clone()).or_default() += 1; }
        std::eprintln!("flat: craft_layout for {} refused: {reasons:?}", uncarried.len());
    });
}

/// The grid `el` lays its children out in, as the scene's last layout
/// says (where the scene lays the store out).
pub(crate) fn grid_geometry(el: El) -> Option<craft_layout::GridGeometry> {
    with_live(|l| l.stats.grid_geometry(*l.links.get(&el)?)).flatten()
}

/// The cell grid child `el` was placed in, `[column, row]`, as the
/// scene's last layout says.
pub(crate) fn grid_cell(el: El) -> Option<[u32; 2]> {
    with_live(|l| l.stats.grid_cell(*l.links.get(&el)?)).flatten()
}
