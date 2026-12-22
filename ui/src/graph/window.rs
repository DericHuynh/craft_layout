//! The installed window: its state (`GRAPH`) and element columns (`COLUMNS`),
//! lent together as a `Graph`, and its lifetime (install, uninstall, fonts).
//!
//! Invariants:
//! - The graph is borrowed in one place (`lend`). `with` applies queued
//!   commands before and after `f`, so `f` sees every mutation sent before
//!   it; `peek` leaves them queued.
//! - No user code, reactive flush or scheduler runs while the graph is
//!   borrowed: a nested access reads `None` rather than aliasing.
//! - The text system outlives a window (`SPARE_TEXT`): fonts and shaping
//!   caches carry over to the next install.

use super::*;

crate::local::window_local! {
    pub(super) static GRAPH: RefCell<Option<WindowState>> = RefCell::new(None);
}

crate::local::window_local! {
    /// The window's element columns (`Elements`): owned here, lent to the
    /// window's stages beside its state (`Graph`).
    pub(super) static COLUMNS: RefCell<Option<Elements>> = RefCell::new(None);
}

/// `f` on the window lent with its columns; `None` when either is missing
/// or busy.
pub(super) fn lend<R>(f: impl FnOnce(&mut Graph<'_>) -> R) -> Option<R> {
    let mut f = Some(f);
    let mut out = None;
    lend_dyn(&mut |graph| out = f.take().map(|f| f(graph)));
    out
}

/// `lend` through one call: the borrows are every caller's.
fn lend_dyn(f: &mut dyn FnMut(&mut Graph<'_>)) {
    GRAPH.with(|win| COLUMNS.with(|tree| {
        let Ok(mut win) = win.try_borrow_mut() else { return };
        let Ok(mut tree) = tree.try_borrow_mut() else { return };
        let (Some(win), Some(tree)) = (win.as_mut(), tree.as_mut()) else { return };
        f(&mut Graph { win, tree })
    }))
}

// Graph mutations waiting for the graph (`send`).
crate::local::window_local! {
    pub(super) static COMMANDS: RefCell<alloc::collections::VecDeque<Command>> = RefCell::new(alloc::collections::VecDeque::new());
}

// The window is ending (`end_window`).
crate::local::window_local! {
    pub(super) static ENDING: core::cell::Cell<bool> = core::cell::Cell::new(false);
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
    pub(super) static WINDOW_SIZE: core::cell::Cell<Xy<f32>> = core::cell::Cell::new(Xy::new(0.0, 0.0));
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
        text_queue: Vec::new(),
        text,
        body,
        overlay: body,
        viewport,
        layout_dirty: true,
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        code_version: craft_planes::hot::render_version(),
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
        rotations: Vec::new(),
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
        flash_resized: Vec::new(),
        flash_paint: Vec::new(),
        flash_removed: Vec::new(),
        removed_unflashed: false,
        flash_shown: Vec::new(),
        flash_tracked: alloc::collections::BTreeMap::new(),
        flash_scopes: Vec::new(),
        frame: 0,
        full_repaint: true,
        canvas_cleared: false,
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
    pub(super) static SPARE_TEXT: RefCell<Option<TextSystem>> = RefCell::new(None);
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
    pub(super) static PENDING_FONTS: RefCell<Vec<&'static [u8]>> = RefCell::new(Vec::new());
}

impl Graph<'_> {
    /// A font arrived: shape every text again, so text set in a fallback
    /// (or in nothing) takes it, and lay out what moves. Each reshaped text
    /// notes a text change, which `invalidation::flags_for` (verified)
    /// turns into the frame flags its readers need.
    pub(super) fn reshape_all(&mut self) {
        let texts: Vec<El> = self.all().into_iter().filter(|&el| self.data(el).is_some_and(|data| data.kind == NodeKind::Text)).collect();
        self.text.clear_caches();
        for el in texts {
            self.refresh_text(el, true);
        }
    }

    pub(super) fn take_pending_fonts(&mut self) {
        let fonts = PENDING_FONTS.with(|fonts| core::mem::take(&mut *fonts.borrow_mut()));
        for font in fonts {
            self.text.add_font(font);
        }
    }
}
