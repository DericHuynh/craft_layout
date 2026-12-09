//! The element tree in the reactive graph (`scene/README.md`, step 3):
//! the element store's links, layout parameters and text, mirrored into a
//! [`craft_scene::Scene`] in the root context, so layout is a projection
//! of the one graph that rules read element by element.
//!
//! The store records the elements each edit touches (`Elements::touched`);
//! once a layout pass, the mirror applies them to the scene: removed
//! subtrees go, new and moved elements are put under their parent, changed
//! parameters and text are set, and children are put in the store's
//! order. Content is measured by the element's own text (`Node`), as the
//! store's solve measures it.
//!
//! While the graph's own solve still paints, the mirror is an oracle:
//! `CRAFT_SCENE=1` turns it on (`CRAFT_SCENE_DEBUG=1` also prints what
//! each pass compared), and each pass checks that every rectangle
//! the scene laid out equals the store's (a mismatch panics, naming the
//! element). With the whole UI suite equal, the store's solve goes and the
//! scene's projection is the layout.

use super::{El, Elements, Graph};
use crate::alloc_prelude::*;
use core::cell::{Cell, RefCell};
use craft_layout::{LayoutParams, Lu, Xy, XyRect};
use craft_scene::{Grammar, Scene, StaticRoot};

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

impl Grammar for Params {
    type Style = Styled;
    type Content = Measured;
    type Inherited = Resolved;
    fn step(&self, passed: &Resolved, style: &Styled) -> Resolved {
        let own = style.own.as_deref();
        let rules = super::rules_step(passed.window, own.map(super::Own::rules), &passed.rules);
        let Some(own) = own else {
            return Resolved { rules, text: crate::style::ResolvedText::default(), style: None, params: alloc::sync::Arc::new(LayoutParams::DEFAULT), floor: crate::style::ContentFloor::None, ..passed.clone() };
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
        Resolved { window: passed.window, rules, text, style: Some(own.style.clone()), params: alloc::sync::Arc::new(params), floor }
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
        super::with(|g| g.tree.context(content.el).map(|node| node.text_size(wrap))).flatten().unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
    }

    fn measure_next(&self, content: &Measured, _: &Resolved, wrap: Lu) -> Option<(Xy<Lu>, Option<Lu>)> {
        super::with(|g| g.tree.context(content.el).and_then(|node| node.text_size_next(wrap))).flatten()
    }

    fn measurer(&self, content: &Measured, resolved: &Resolved) -> Option<(alloc::rc::Rc<dyn craft_flat::Measure>, u64)> {
        // (A text that fits its room is refused: `refused`.)
        let wraps = wraps(resolved);
        Some((alloc::rc::Rc::new(UiMeasure(*content, wraps)), content.edits ^ (u64::from(wraps) << 63)))
    }

    fn min_width(&self, content: &Measured, _: &Resolved) -> Lu {
        super::with(|g| g.tree.context(content.el).map(|node| node.text_min_width())).flatten().unwrap_or(Lu::ZERO)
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

type UiScene = Scene<Params, StaticRoot>;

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
    static SCENE: Cell<Option<UiScene>> = Cell::new(None);
    /// Each mirrored element's scene element.
    static MAP: RefCell<Links> = RefCell::new(Links::new());
    /// What the scene's layout rule knows beyond rectangles (a grid's
    /// tracks).
    static STATS: RefCell<Option<craft_scene::SceneStats>> = RefCell::new(None);
    /// The bounds log's count the last pass read up to.
    static SINCE: Cell<u64> = Cell::new(0);
    /// The resolved styles' log count the last pass read up to.
    static RESOLVED_SINCE: Cell<u64> = Cell::new(0);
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

/// What the store says about a touched element.
enum Step {
    /// Gone from the store (with its subtree).
    Gone(El),
    /// In the store: under `parent`, with these parameters.
    Put { el: El, depth: u32, parent: Option<El>, style: Styled, edits: u64, kids: u32 },
    /// In the store, its links as they were: its own style and content.
    Own { el: El, style: Styled, edits: u64 },
}

/// One pass's edits, read from the store.
struct Plan {
    steps: Vec<Step>,
    /// Parents whose children to put in the store's order, and that order.
    orders: Vec<(El, Vec<El>)>,
    /// Whether `steps` come parents first (else they are sorted so).
    ordered: bool,
    window: Xy<Lu>,
    scale: Option<craft_layout::PixelScale>,
    root: El,
    root_params: Styled,
    /// The window's layout rules (`Graph::layout_defaults`).
    defaults: crate::style::LayoutDefaults,
    /// The window's size, in logical pixels (`Graph::viewport`).
    viewport: Xy<f32>,
}

fn depth(tree: &Elements, mut el: El) -> u32 {
    let mut d = 0;
    while let Some(p) = tree.parent(el) {
        el = p;
        d += 1;
    }
    d
}

/// Reads the edits since the last pass (everything, the first time).
fn plan(g: &mut Graph, first: bool) -> Plan {
    let window = Xy::new(crate::math::lu(g.viewport.x), crate::math::lu(g.viewport.y));
    plan_of(&mut g.tree, first, window, g.pixel_scale, g.layout_defaults, g.viewport)
}

/// The same, of the store alone.
fn plan_of(tree: &mut Elements, first: bool, window: Xy<Lu>, scale: Option<craft_layout::PixelScale>, defaults: crate::style::LayoutDefaults, viewport: Xy<f32>) -> Plan {
    let root = tree.root();
    let own = |tree: &Elements, el: El| Styled { own: tree.context(el).map(|data| alloc::sync::Arc::new(super::Own::of(data, viewport))) };
    let root_params = own(tree, root);
    let put = |tree: &Elements, el: El, parent: Option<El>, depth: u32| {
        if let Some(params) = tree.params(el) { super::flat_census::note(el, params, tree.first_child(el).is_some()); }
        let edits = tree.context(el).map_or(0, |node| node.text_generation());
        Step::Put { el, depth, parent, style: own(tree, el), edits, kids: 0 }
    };
    if first {
        // Everything, parents first and each list in order: the scene is
        // new, so its lists come out as the store's.
        tree.record_touches(true);
        let mut steps = Vec::with_capacity(tree.slot_count());
        let mut stack = alloc::vec![(root, None, 0u32)];
        let mut kids = Vec::new();
        while let Some((el, parent, depth)) = stack.pop() {
            steps.push(put(tree, el, parent, depth));
            kids.clear();
            kids.extend(tree.children(el));
            if let Some(Step::Put { kids: n, .. }) = steps.last_mut() { *n = kids.len() as u32; }
            stack.extend(kids.iter().rev().map(|&c| (c, Some(el), depth + 1)));
        }
        return Plan { steps, orders: Vec::new(), ordered: true, window, scale, root, root_params, defaults, viewport };
    }
    let (mut touched, mut own_only) = tree.take_touched();
    // A touched element's content edit is a text change unless it is new.
    touched.sort_unstable();
    touched.dedup();
    own_only.sort_unstable();
    own_only.dedup();
    let mut steps = Vec::with_capacity(touched.len() + own_only.len());
    // Own edits alone: no links, no order to compare.
    for &el in &own_only {
        if touched.binary_search(&el).is_ok() { continue; }
        let Some(data) = tree.context(el) else { continue };
        let edits = data.text_generation();
        steps.push(Step::Own { el, style: own(tree, el), edits });
    }
    let mut parents = alloc::collections::BTreeSet::new();
    for &el in &touched {
        if !tree.contains(el) {
            steps.push(Step::Gone(el));
            continue;
        }
        let parent = tree.parent(el);
        if let Some(p) = parent { parents.insert(p); }
        parents.insert(el);
        steps.push(put(tree, el, parent, depth(tree, el)));
    }
    let orders = parents.into_iter().filter(|p| tree.contains(*p)).map(|p| (p, tree.children(p).collect())).collect();
    Plan { steps, orders, ordered: false, window, scale, root, root_params, defaults, viewport }
}

/// Applies a pass's edits to the scene.
fn apply(cx: &mut crate::rx::Ctx<'static>, scene: UiScene, plan: Plan) {
    MAP.with(|map| {
        let mut map = map.borrow_mut();
        map.insert(plan.root, scene.root());
        cx.transaction(|cx| {
            if cx[scene.window] != plan.window { cx[scene.window] = plan.window; }
            if cx[scene.scale] != plan.scale { cx[scene.scale] = plan.scale; }
            if cx[scene.root_value].window != plan.defaults { cx[scene.root_value] = Resolved::above_root(plan.defaults); }
            scene.set_style(cx, scene.root(), plan.root_params);
            let gone: Vec<El> = plan.steps.iter().filter_map(|s| match s { Step::Gone(el) => Some(*el), _ => None }).collect();
            let mut put = plan.steps;
            if !gone.is_empty() { put.retain(|s| !matches!(s, Step::Gone(_))); }
            for el in gone {
                let Some(s) = map.remove(&el) else { continue };
                map.remove_back(&s);
                if cx.get(scene.nodes, &s).is_none() { continue; }
                // What the removal takes with it: its subtree, unmapped.
                let mut stack: Vec<craft_scene::El> = cx.get(scene.children, &s).cloned().unwrap_or_default();
                while let Some(at) = stack.pop() {
                    if let Some(kids) = cx.get(scene.children, &at) { stack.extend(kids.iter().copied()); }
                    if let Some(el) = map.remove_back(&at) { map.remove(&el); }
                }
                scene.remove(cx, s);
            }
            if !plan.ordered { put.sort_by_key(|s| match s { Step::Put { depth, .. } => *depth, _ => 0 }); }
            for step in put {
                let (el, parent, params, edits, kids) = match step {
                    Step::Put { el, parent, style, edits, kids, .. } => (el, parent, style, edits, kids),
                    Step::Own { el, style, edits } => {
                        if let Some(&s) = map.get(&el) {
                            scene.set_style(cx, s, style);
                            scene.set_content(cx, s, Some(Measured { el, edits }));
                        }
                        continue;
                    }
                    Step::Gone(_) => continue,
                };
                let Some(parent) = parent else { continue };
                let Some(&p) = map.get(&parent) else { continue };
                let content = Some(Measured { el, edits });
                match map.get(&el).copied() {
                    Some(s) => {
                        scene.set_style(cx, s, params);
                        scene.set_content(cx, s, content);
                        if cx.get(scene.nodes, &s).and_then(|n| n.parent) != Some(p) { scene.move_to(cx, s, p, usize::MAX); }
                    }
                    None => {
                        let s = scene.add_expecting(cx, p, params, content, kids as usize);
                        map.insert(el, s);
                    }
                }
            }
            for (parent, children) in plan.orders {
                let Some(&p) = map.get(&parent) else { continue };
                let want: Vec<craft_scene::El> = children.iter().filter_map(|c| map.get(c).copied()).collect();
                let Some(have) = cx.get(scene.children, &p).filter(|have| **have != want).cloned() else { continue };
                // The fewest moves: what stands in order already stays.
                for (c, before) in craft_scene::reorder(&have, &want) {
                    let at = before.and_then(|b| cx.get(scene.children, &p).and_then(|list| list.iter().filter(|&&x| x != c).position(|&x| x == b)));
                    scene.move_to(cx, c, p, at.unwrap_or(usize::MAX));
                }
            }
        });
    });
}

/// After the store's solve: brings the scene up to date with the store,
/// lays it out, and checks every rectangle against the store's.
pub(crate) fn sync() {
    if !enabled() || lays_out() { return; }
    let first = SCENE.with(|s| s.get()).is_none();
    // The edits are taken once the root is in hand: a pass nested in one
    // that holds it (a destructor settling while a row is disposed) leaves
    // them to the next.
    let checked = crate::rx::with_root(|cx| {
        let plan = super::with(|g| plan(g, first))?;
        let scene = match SCENE.with(|s| s.get()) {
            Some(scene) => scene,
            None => {
                threads_from_env();
                let (scene, stats) = UiScene::new(cx, Params, plan.root_params.clone(), Resolved::above_root(plan.defaults), plan.window);
                STATS.with(|s| *s.borrow_mut() = Some(stats));
                SCENE.with(|s| s.set(Some(scene)));
                scene
            }
        };
        apply(cx, scene, plan);
        let pairs: Vec<(El, craft_scene::El)> = MAP.with(|m| m.borrow().iter().map(|(a, b)| (*a, *b)).collect());
        Some(pairs.into_iter().map(|(el, s)| (el, scene.bounds_of(cx, s))).collect::<Vec<_>>())
    });
    let Some(Some(checked)) = checked else { return };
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

/// Forgets the scene: its root is ending.
pub(crate) fn uninstall() {
    SCENE.with(|s| s.set(None));
    RESOLVED_SINCE.with(|s| s.set(0));
    MAP.with(|m| m.borrow_mut().clear());
}

/// A layout pass by the scene: the store's edits since the last pass
/// applied to it, and the rectangles that changed. `None` while the root
/// is held (a pass nested in one that holds it): the store solves itself,
/// and the edits wait for the next pass.
pub(crate) fn pass(window: Xy<Lu>) -> Option<Vec<(El, XyRect)>> {
    if !crate::rx::root_free() { return None; }
    let first = SCENE.with(|s| s.get()).is_none();
    let mut plan = super::with(|g| plan(g, first))?;
    plan.window = window;
    // Elements added, moved or removed: the content around them changed
    // (a scroll's extent), even where no rectangle that stays moved.
    if plan.steps.iter().any(|s| !matches!(s, Step::Own { .. })) { super::with(|g| g.geometry_changed()); }
    crate::rx::with_root(|cx| {
        let scene = match SCENE.with(|s| s.get()) {
            Some(scene) => scene,
            None => {
                let (scene, stats) = UiScene::new(cx, Params, plan.root_params.clone(), Resolved::above_root(plan.defaults), plan.window);
                STATS.with(|s| *s.borrow_mut() = Some(stats));
                SCENE.with(|s| s.set(Some(scene)));
                scene
            }
        };
        apply(cx, scene, plan);
        // The styles the edits changed, resolved: the store takes its
        // copies (texts shaped in them, parameters, floors, directions),
        // and the texts it shaped again go to the scene before layout
        // measures them.
        let (keys, now) = cx.changed_since(scene.resolved, RESOLVED_SINCE.with(|s| s.get()));
        RESOLVED_SINCE.with(|s| s.set(now));
        let changed: Vec<(El, Resolved)> = MAP.with(|m| {
            let m = m.borrow();
            match keys {
                Some(keys) => keys.into_iter().filter_map(|s| Some((*m.back(&s)?, cx.get(scene.resolved, &s)?.clone()))).collect(),
                None => m.iter().filter_map(|(el, s)| Some((*el, cx.get(scene.resolved, s)?.clone()))).collect(),
            }
        });
        if !changed.is_empty() {
            let reshaped = super::with(|g| { g.take_resolved(changed); self::plan(g, false) });
            if let Some(mut reshaped) = reshaped {
                reshaped.window = window;
                apply(cx, scene, reshaped);
            }
        }
        check_resolved(cx, scene);
        let (keys, now) = cx.changed_since(scene.bounds, SINCE.with(|s| s.get()));
        #[cfg(feature = "std")]
        report();
        SINCE.with(|s| s.set(now));
        match keys {
            // Each element whose rectangle the pass changed.
            Some(keys) => MAP.with(|m| { let m = m.borrow(); let mut corners = Default::default(); keys.into_iter().filter_map(|s| Some((*m.back(&s)?, scene.bounds_with(cx, s, &mut corners)?))).collect() }),
            None => MAP.with(|m| { let mut corners = Default::default(); m.borrow().iter().filter_map(|(el, s)| Some((*el, scene.bounds_with(cx, *s, &mut corners)?))).collect() }),
        }
    })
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
fn check_resolved(cx: &crate::rx::Ctx<'static>, scene: UiScene) {
    #[cfg(feature = "std")]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var("CRAFT_SCENE_STYLE").as_deref() == Ok("check")) { return; }
        let pairs: Vec<(El, craft_scene::El)> = MAP.with(|m| m.borrow().iter().map(|(a, b)| (*a, *b)).collect());
        super::with(|g| {
            for (el, s) in pairs {
                if !g.tree.contains(el) || g.data(el).is_none() { continue; }
                let Some(resolved) = scene.style_of(cx, s) else { panic!("the scene resolved no style for {el:?}") };
                assert_eq!(resolved.layout_rules(), g.layout_rules(el), "the scene's layout rules for {el:?} differ from the store's");
                assert_eq!(resolved.text, g.resolved_text(el), "the scene's text style for {el:?} differs from the store's");
                assert_eq!(Some(&*resolved.params), g.tree.params(el), "the scene's layout parameters for {el:?} differ from the store's");
                assert_eq!(resolved.floor, g.floor_of(el), "the scene's content floor for {el:?} differs from the store's");
            }
        });
    }
    let _ = (cx, scene);
}

/// With `CRAFT_FLAT_REPORT` set, which engine laid the pass out: craft_flat,
/// or craft_layout with the elements craft_flat refused and why.
#[cfg(feature = "std")]
fn report() {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("CRAFT_FLAT_REPORT").is_some()) || !flat_in_scene() { return; }
    STATS.with(|st| {
        let st = st.borrow();
        let Some(st) = st.as_ref() else { return };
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
    let s = MAP.with(|m| m.borrow().get(&el).copied())?;
    STATS.with(|st| st.borrow().as_ref()?.grid_geometry(s))
}

/// The cell grid child `el` was placed in, `[column, row]`, as the
/// scene's last layout says.
pub(crate) fn grid_cell(el: El) -> Option<[u32; 2]> {
    let s = MAP.with(|m| m.borrow().get(&el).copied())?;
    STATS.with(|st| st.borrow().as_ref()?.grid_cell(s))
}
