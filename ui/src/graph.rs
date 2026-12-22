//! The element graph: the window's element store. Structure and each
//! element's visual data live here; the scene (`graph/scene.rs`) declares
//! them to craft_flat, which solves the rectangles that painting and hit
//! testing read.
//!
//! Layout is incremental: a binding that changes an element's style updates
//! that element's declaration, and craft_flat re-solves only the sizes it
//! reaches. Text is shaped once per string (see [`crate::text`]) and
//! measured from the node's shaped block.
//!
//! This file holds the window's state (`Graph`, `WindowState`), the state
//! bits and the window's subsystems' records; the rest is split by concern,
//! each module stating its invariants at its top:
//!
//! | module | what |
//! |---|---|
//! | `window` | the installed window, lent as a `Graph`; install, fonts |
//! | `commands` | mutations sent from view code (`send`, `set`) |
//! | `tree` | creating, finding, moving, removing; parents and children |
//! | `node` | an element's record (`Node`, `Extra`, `TextPart`) |
//! | `styles` | interned styles, style writes, kept elements |
//! | `rules` | layout rules and text styles inherited; theme scopes |
//! | `states` | interaction state bits, `:has()`, peers and groups |
//! | `content` | text, images, icons, canvases; content queries |
//! | `scroll` | scroll offsets, sticky, scrolling into view |
//! | `passes` | layout passes and what waits for them |
//! | `queries` | bounds, window maps, reach, paths, visibility |
//! | `hit` | hit testing |
//! | `frame` | painting a frame (its own stage table) |
//! | `compositor` | layers: choice and bookkeeping |
//! | `switches` | developer switches: flashes, moves, compositing |
//! | `census` | the storage census |
#![deny(unused_must_use)]

mod switches;
#[allow(unused_imports)]
pub use self::switches::*;
mod node;
#[allow(unused_imports)]
pub use self::node::*;
mod rules;
#[allow(unused_imports)]
pub use self::rules::*;
mod styles;
#[allow(unused_imports)]
pub use self::styles::*;
mod census;
#[allow(unused_imports)]
pub use self::census::*;
mod hit;
#[allow(unused_imports)]
pub use self::hit::*;
mod states;
#[allow(unused_imports)]
pub use self::states::*;
mod window;
#[allow(unused_imports)]
pub use self::window::*;
mod commands;
pub(crate) use commands::FocusScope;
#[allow(unused_imports)]
pub use self::commands::*;
mod tree;
#[allow(unused_imports)]
pub use self::tree::*;
mod content;
#[allow(unused_imports)]
pub use self::content::*;
mod scroll;
#[allow(unused_imports)]
pub use self::scroll::*;
mod queries;
#[allow(unused_imports)]
pub use self::queries::*;
mod passes;
#[allow(unused_imports)]
pub use self::passes::*;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::{Bounds, CanvasOp};
use crate::style::{Display, NodeKind, ResolvedText, Rgba, Style, Transform};
use crate::text::{TextBlock, TextFormat, TextSystem};
use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::{Cell, RefCell};
use craft_flat::declare::Xy;
mod compositor;
mod elements;
pub(crate) mod scene;
pub(crate) use elements::{ElView, Elements};

/// A layout pass's result: the rectangles that changed, and the rows
/// shifted together (`Elements::publish`).
pub(crate) type Laid = (Vec<(El, (Option<craft_flat::declare::XyRect>, craft_flat::declare::XyRect))>, Vec<(El, elements::Off)>);

mod frame;
mod focus;
mod a11y;
mod overlays;
mod inputs;
mod pool;
use crate::invalidation::class;
#[cfg(any(feature = "std", test))]
use crate::{memory::RustVec, style::attribute::{self, Cache, Inherit}};
use inputs::Watched;
pub(crate) use inputs::Change;
pub use frame::{Frame, PixelMove};
pub use compositor::{Composite, LayerFrame, LayerTransform};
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

pub(crate) const READ_ONLY: u32 = 1 << 14;

pub(crate) const REQUIRED: u32 = 1 << 15;

pub(crate) const MULTILINE: u32 = 1 << 16;

pub(crate) const ACTIVE_DESCENDANT: u32 = 1 << 17;

pub(crate) const BUSY: u32 = 1 << 18;

pub(crate) const CURRENT: u32 = 1 << 19;
/// The controls inside it are out of Tab's order (`State::ArrowsOnly`).
pub(crate) const ARROWS_ONLY: u32 = 1 << 20;

/// The first bit apps' `Names<kind::State>`s get (`crate::condition`).
pub(crate) const FIRST_APP_STATE: u32 = 20;

pub(crate) use crate::held::{ElementText, Held};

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
    /// Styles opening a matrix in the paint stream. Axis-aligned styles
    /// elsewhere in the window do not prevent integer scroll copies.
    rotations: Vec<El>,
    /// Elements with concentric corners (`Style::concentric`); stale
    /// entries are dropped as they are found.
    concentric: Vec<El>,
    /// How many elements keep `has` bits: state changes walk their
    /// ancestors only while there are some.
    has_watchers: usize,
    pub(crate) text: TextSystem,
    /// Text elements to shape again, and whether their wrapping turned
    /// (`refresh_text_with`): shaped together, on the pool, before layout
    /// or paint reads them (`flush_texts`).
    pub(crate) text_queue: Vec<(El, bool)>,
    pub body: El,
    pub overlay: El,
    pub viewport: Xy<f32>,
    pub layout_dirty: bool,
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    pub(crate) code_version: u64,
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
    /// Device pixels scrolled by all containers since the viewport last
    /// changed. Bounds how far a waiting element could have moved.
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
    /// Among `flash_layout`, those whose corner stayed: resized in place,
    /// their descendants unmoved by it (a descendant that moved is listed
    /// itself), so their flash is their own box, not their subtree's.
    flash_resized: Vec<El>,
    /// Elements whose paint changed this frame, while flashes are on,
    /// each with what it damaged on the canvas (its old and new ink where
    /// they differ; empty when not known, in a layer's space).
    flash_paint: Vec<(El, IRect)>,
    /// Where elements removed since the last frame showed, while flashes
    /// are on.
    flash_removed: Vec<IRect>,
    /// An element went while flashes were off, since the last frame.
    removed_unflashed: bool,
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
    /// Rebuild every segment and repaint the canvas.
    full_repaint: bool,
    /// Resizing discarded the canvas, but the segment cache is still valid
    /// for elements whose inputs did not change.
    canvas_cleared: bool,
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
    pub(crate) pixel_scale: Option<craft_flat::declare::PixelScale>,
}

impl crate::routing::Key for El {
    #[inline(always)]
    fn same(&self, other: &Self) -> bool {
        self == other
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
    use super::with;

    #[test]
    fn scope_direction_survives_cached_styles_and_kept_rows() {
        use crate::style::{Dir, LayoutDefaults, ScopedLayout, new_scope, set_scope_direction};
        let scope = new_scope(LayoutDefaults::CRAFT);
        let direction = HostCell::new(Dir::Ltr);
        let source = direction.clone();
        let mut h = Harness::rx(300.0, 200.0, move |_| {
            column().id(Ids::List).child(crate::rx::provide_with(ScopedLayout(scope), move |cx| {
                cx.effect(move |cx| source.get(cx), move |_, dir| set_scope_direction(scope.id, dir));
                column().id(Ids::Title)
                    .child(column().id(Ids::Row(0)))
                    .child(column().id(Ids::Row(1)).dir(Dir::Ltr)).into()
            })).into()
        });
        h.frame();
        let (title, row, cached) = with(|g| {
            let title = g.find_id(Id::new(Ids::Title)).unwrap();
            let row = g.find_id(Id::new(Ids::Row(0))).unwrap();
            g.set_kept(row, true);
            (title, row, g.data(title).unwrap().style.clone())
        }).unwrap();
        direction.set(Dir::Rtl);
        h.frame();
        with(|g| {
            assert!(g.data(title).unwrap().rtl());
            g.set_style_shared(title, cached);
            g.set_kept(row, false);
        }).unwrap();
        h.frame();
        with(|g| {
            assert!(g.data(title).unwrap().rtl());
            assert!(g.data(row).unwrap().rtl());
            let mut cached = g.style_resolver();
            for el in [title, row] {
                let expected = g.layout_rules_walk(el);
                assert_eq!(cached(el).0, expected);
                assert_eq!(g.data(el).unwrap().resolved.as_ref().unwrap().layout_rules(), expected);
            }
            for id in [Ids::List, Ids::Row(1)] {
                assert!(!g.data(g.find_id(Id::new(id)).unwrap()).unwrap().rtl());
            }
        }).unwrap();
        direction.set(Dir::Ltr);
        h.frame();
        with(|g| assert!(!g.data(row).unwrap().rtl())).unwrap();
    }

    /// A title over 40 rows in a scrolling list.
    #[crate::view]
    fn rows(_: &mut Ui) {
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
                    .child(column().child(crate::rx::label(crate::rx::Text::untranslated("deep")).id(Ids::D(1))))
                    .into()
            })).into()
        });
        h.frame();
        // Keep the reference cache between frames. Check both the early
        // cutoff and eviction, then compare the cache and the live scene
        // with a fresh walk from the root.
        let mut cache = hashbrown::HashMap::new();
        let mut deep = |changed: Option<bool>| with(|graph| {
            let el = graph.find_id(Id::new(Ids::D(1)))?;
            let style = super::rules::TextStyle(graph);
            if let Some(changed) = changed {
                let edited = graph.find_id(Id::new(Ids::D(0))).unwrap();
                assert_eq!(super::attribute::edited(&style, &mut cache, edited), changed);
                assert_eq!(cache.contains_key(&el), !changed);
            }
            let text = super::attribute::resolve::<super::RustVec, _, _>(&style, &mut cache, el);
            assert_eq!(text, graph.resolved_text_walk(el));
            assert_eq!(text, graph.data(el).unwrap().text_style());
            Some(text.color)
        }).flatten();
        let outer = deep(None).unwrap();
        // The color it inherits anyway, set on the element itself: its
        // resolved style is the same.
        inner.set(Some(0x112233));
        h.frame();
        assert_eq!(deep(Some(false)), Some(outer));
        // Another color: the subtree follows.
        inner.set(Some(0x445566));
        h.frame();
        assert_eq!(deep(Some(true)), Some(rgb(0x445566).into()));
        assert_ne!(deep(None), Some(outer));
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

/// A press on a drag source (`events::pointer_down`) and, once a drag, its
/// data.
pub(crate) struct Drag {
    pub source: El,
    pub from: (f32, f32),
    pub data: Option<crate::events::DragData>,
}

/// Where the pointer is and what it holds: hovered and pressed paths, its position, a drag.
#[derive(Default)]
pub(crate) struct Pointer {
    pub(crate) hovered: Vec<El>,
    pub(crate) pressed: Vec<El>,
    /// A control disabled during the press. Capture remains for the release,
    /// but motion cannot reactivate it and the release cannot click.
    pub(crate) press_cancelled: bool,
    /// An overlay handled the outside press before a backdrop could receive it.
    pub(crate) overlay_handled_press: bool,
    pub(crate) at: Option<(f32, f32)>,
    /// A press on a drag source, and once it moves past the slop, the
    /// data it carries.
    pub(crate) drag: Option<Drag>,
}

/// Focus: the focused element, where focus returns when an overlay closes, the open modals and focus scopes.
#[derive(Default)]
pub(crate) struct Focus {
    pub(crate) focused: Option<El>,
    pub(crate) previous: Option<El>,
    /// Where focus goes after the focused element was removed with its
    /// overlay: the element the overlay is anchored to, and whether focus
    /// was visible. `app::settle` applies it.
    pub(crate) focus_return: Option<crate::focus::Return>,
    /// The configuration of mounted scopes, including ones animating out.
    pub(crate) scope_setup: hashbrown::HashMap<El, FocusScopeSetup>,
    pub(crate) modality: crate::focus::Modality,
    /// Open focus scopes, oldest first, with the previous focus and its visibility.
    pub(crate) modals: Vec<(El, Option<El>, bool, FocusScope)>,
    /// A modal that just opened: focus moves into it once it is built.
    pub(crate) modal_focus: Option<(El, bool, Option<crate::name::NameId>)>,
    /// Each landmark focus was in, with the element it was last on there:
    /// where F6 takes focus back to (`crate::focus`).
    pub(crate) landmark_last: Vec<(El, El)>,
    /// An element that mounted asking for focus (`Element::auto_focus`).
    pub(crate) auto_focus: Option<El>,
}

#[derive(Default)]
pub(crate) struct FocusScopeSetup {
    pub(crate) initial_focus: Option<crate::name::NameId>,
    pub(crate) kind: Option<FocusScope>,
    pub(crate) restore_to: Option<El>,
    pub(crate) restore_with: Option<crate::focus::RestoreCallback>,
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
    #[cfg(feature = "inspector")]
    pub(crate) bindings: Option<hashbrown::HashMap<El, Vec<alloc::rc::Rc<crate::debug::Observation>>>>,
    /// Where each element was built (the builder's caller), while
    /// [`record_sites`] is on: what the inspector shows, so a style can be
    /// traced to the line that wrote it. Off, nothing is kept per element.
    pub(crate) made_at: hashbrown::HashMap<El, &'static core::panic::Location<'static>>,
    /// The work done since it was last read (`Harness::work`).
    pub(crate) work: Work,
}
