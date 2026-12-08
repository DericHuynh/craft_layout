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

use super::{El, Graph};
use crate::alloc_prelude::*;
use core::cell::{Cell, RefCell};
use craft_layout::{LayoutParams, Lu, Xy, XyRect};
use craft_scene::{Grammar, Scene, StaticRoot};

/// craft_ui's layout as a scene's style language, at the parameter level:
/// an element's style is the layout parameters the graph resolved for it;
/// its content is its text, measured by the graph.
pub(crate) struct Params;

/// An element's text: the element, and how many times its content changed
/// (a new count measures it again).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Measured {
    el: El,
    edits: u64,
}

impl Grammar for Params {
    type Style = LayoutParams;
    type Content = Measured;
    type Inherited = ();

    fn step(&self, _: &(), _: &LayoutParams) {}

    fn params(&self, style: &LayoutParams, _: Option<&Measured>, _: &()) -> LayoutParams {
        *style
    }

    fn measure(&self, content: &Measured, _: &(), wrap: Option<Lu>) -> Xy<Lu> {
        super::with(|g| g.tree.context(content.el).map(|node| node.text_size(wrap))).flatten().unwrap_or(Xy::new(Lu::ZERO, Lu::ZERO))
    }

    fn min_width(&self, content: &Measured, _: &()) -> Lu {
        super::with(|g| g.tree.context(content.el).map(|node| node.text_min_width())).flatten().unwrap_or(Lu::ZERO)
    }
}

type UiScene = Scene<Params, StaticRoot>;

crate::local::window_local! {
    static SCENE: Cell<Option<UiScene>> = Cell::new(None);
    /// Each mirrored element's scene element.
    static MAP: RefCell<hashbrown::HashMap<El, craft_scene::El>> = RefCell::new(hashbrown::HashMap::new());
    /// Content edits so far (`Measured::edits`).
    static EDITS: Cell<u64> = Cell::new(0);
}

#[cfg(feature = "std")]
std::thread_local! {
    static ON: Cell<Option<bool>> = Cell::new(None);
}

/// Whether the mirror runs (`CRAFT_SCENE=1`).
pub(crate) fn enabled() -> bool {
    #[cfg(feature = "std")]
    {
        ON.with(|on| *on.get().get_or_insert_with(|| std::env::var("CRAFT_SCENE").is_ok_and(|v| v == "1")))
    }
    #[cfg(not(feature = "std"))]
    false
}

/// What the store says about a touched element.
enum Step {
    /// Gone from the store (with its subtree).
    Gone(El),
    /// In the store: under `parent`, with these parameters.
    Put { el: El, depth: u32, parent: Option<El>, params: LayoutParams, edited: bool },
}

/// One pass's edits, read from the store.
struct Plan {
    steps: Vec<Step>,
    /// Parents whose children to put in the store's order, and that order.
    orders: Vec<(El, Vec<El>)>,
    window: Xy<Lu>,
    scale: Option<craft_layout::PixelScale>,
    root: El,
    root_params: LayoutParams,
}

fn depth(g: &Graph, mut el: El) -> u32 {
    let mut d = 0;
    while let Some(p) = g.tree.parent(el) {
        el = p;
        d += 1;
    }
    d
}

/// Reads the edits since the last pass (everything, the first time).
fn plan(g: &mut Graph, first: bool) -> Plan {
    let root = g.tree.root();
    let mut touched = if first {
        g.tree.record_touches(true);
        let mut all = Vec::new();
        let mut stack = alloc::vec![root];
        while let Some(el) = stack.pop() {
            all.push(el);
            stack.extend(g.tree.children(el));
        }
        all
    } else {
        g.tree.take_touched()
    };
    // A touched element's content edit is a text change unless it is new.
    touched.sort_unstable();
    touched.dedup();
    let mut steps = Vec::with_capacity(touched.len());
    let mut parents = alloc::collections::BTreeSet::new();
    for &el in &touched {
        if !g.tree.contains(el) {
            steps.push(Step::Gone(el));
            continue;
        }
        let parent = g.tree.parent(el);
        if let Some(p) = parent { parents.insert(p); }
        parents.insert(el);
        let params = g.tree.params(el).copied().unwrap_or(LayoutParams::DEFAULT);
        super::flat_census::note(el, &params, g.tree.first_child(el).is_some());
        steps.push(Step::Put { el, depth: depth(g, el), parent, params, edited: true });
    }
    let orders = parents.into_iter().filter(|p| g.tree.contains(*p)).map(|p| (p, g.tree.children(p).collect())).collect();
    let window = Xy::new(crate::math::lu(g.viewport.x), crate::math::lu(g.viewport.y));
    let root_params = g.tree.params(root).copied().unwrap_or(LayoutParams::DEFAULT);
    Plan { steps, orders, window, scale: g.pixel_scale, root, root_params }
}

/// Applies a pass's edits to the scene.
fn apply(cx: &mut crate::rx::Ctx<'static>, scene: UiScene, plan: Plan) {
    MAP.with(|map| {
        let mut map = map.borrow_mut();
        map.insert(plan.root, scene.root());
        cx.transaction(|cx| {
            if cx[scene.window] != plan.window { cx[scene.window] = plan.window; }
            if cx[scene.scale] != plan.scale { cx[scene.scale] = plan.scale; }
            scene.set_style(cx, scene.root(), plan.root_params);
            let (mut gone, mut put): (Vec<_>, Vec<_>) = plan.steps.into_iter().partition(|s| matches!(s, Step::Gone(_)));
            for step in gone.drain(..) {
                let Step::Gone(el) = step else { continue };
                if let Some(s) = map.remove(&el) && cx.get(scene.nodes, &s).is_some() { scene.remove(cx, s); }
            }
            // What a removal took with it.
            map.retain(|_, s| cx.get(scene.nodes, s).is_some());
            put.sort_by_key(|s| match s { Step::Put { depth, .. } => *depth, Step::Gone(_) => 0 });
            for step in put {
                let Step::Put { el, parent, params, edited, .. } = step else { continue };
                let Some(parent) = parent else { continue };
                let Some(&p) = map.get(&parent) else { continue };
                let edits = if edited { EDITS.with(|e| { e.set(e.get() + 1); e.get() }) } else { 0 };
                let content = Some(Measured { el, edits });
                match map.get(&el).copied() {
                    Some(s) => {
                        scene.set_style(cx, s, params);
                        scene.set_content(cx, s, content);
                        if cx.get(scene.nodes, &s).and_then(|n| n.parent) != Some(p) { scene.move_to(cx, s, p, usize::MAX); }
                    }
                    None => {
                        let s = scene.add(cx, p, params, content);
                        map.insert(el, s);
                    }
                }
            }
            for (parent, children) in plan.orders {
                let Some(&p) = map.get(&parent) else { continue };
                let want: Vec<craft_scene::El> = children.iter().filter_map(|c| map.get(c).copied()).collect();
                if cx.get(scene.children, &p).is_some_and(|have| *have != want) {
                    for (i, c) in want.into_iter().enumerate() { scene.move_to(cx, c, p, i); }
                }
            }
        });
    });
}

/// After the store's solve: brings the scene up to date with the store,
/// lays it out, and checks every rectangle against the store's.
pub(crate) fn sync() {
    if !enabled() { return; }
    let first = SCENE.with(|s| s.get()).is_none();
    let Some(plan) = super::with(|g| plan(g, first)) else { return };
    let checked = crate::rx::with_root(|cx| {
        let scene = match SCENE.with(|s| s.get()) {
            Some(scene) => scene,
            None => {
                let (scene, _) = UiScene::new(cx, Params, plan.root_params, (), plan.window);
                SCENE.with(|s| s.set(Some(scene)));
                scene
            }
        };
        apply(cx, scene, plan);
        let pairs: Vec<(El, craft_scene::El)> = MAP.with(|m| m.borrow().iter().map(|(a, b)| (*a, *b)).collect());
        pairs.into_iter().map(|(el, s)| (el, scene.bounds_of(cx, s))).collect::<Vec<_>>()
    });
    let Some(checked) = checked else { return };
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
        if ::std::env::var("CRAFT_SCENE_DEBUG").is_ok() { ::std::eprintln!("scene: compared {compared} of {total}"); }
    });
}

fn same(a: &XyRect, b: &XyRect) -> bool {
    a.x == b.x && a.y == b.y
}

/// Forgets the scene: its root is ending.
pub(crate) fn uninstall() {
    SCENE.with(|s| s.set(None));
    MAP.with(|m| m.borrow_mut().clear());
}
