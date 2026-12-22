//! Layout passes and what follows them: window resizes, pixel snapping, the
//! pass lifecycle, requests that wait for the next layout, and the epochs
//! conditions read.
//!
//! Invariants:
//! - A pass runs only when one is due (`pass_begin`); its end places anchored
//!   overlays, which may make another due, up to `LAYOUT_PASSES`.
//! - Post-layout requests run in the order asked, scrolls before reveals; a
//!   newer request of one kind for one element replaces the older.
//! - `condition_epoch` changes whenever the state bits or the layout do.

use super::*;

impl Graph<'_> {
    #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
    pub(crate) fn refresh_code(&mut self) {
        let version = craft_planes::hot::render_version();
        if version != self.code_version {
            self.code_version = version;
            self.layout_dirty = true;
            self.paint_dirty = true;
            self.full_repaint = true;
        }
    }

    /// The window is now `width` × `height`: what reads its size (screen
    /// lengths, `env::Env::Window`) is told, and scrolls count as moved.
    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        if self.viewport != Xy::new(width, height) {
            self.scroll_epoch += 1;
            // The demand rectangle extends one viewport in each direction.
            // Its furthest edge advances by at most twice the device size
            // increase. Charge that distance instead of waking every row on
            // each one-pixel resize. Shrinking cannot bring a row closer.
            let before = self.viewport_px();
            self.viewport = Xy::new(width, height);
            let after = self.viewport_px();
            let growth = (after.x1 - before.x1).max(after.y1 - before.y1).max(0);
            self.scroll_travel += 2 * i64::from(growth);
            { let t = &mut self.tree.touched; t.all = t.watched; }
            crate::rx::env::changed(crate::rx::env::Env::Window);
        }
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
        // A resized canvas starts blank. Layout moves, viewport readers
        // and newly visible stale elements queue their own paint work.
        // Leave any pending rebuild (e.g. a scale change) in force.
        self.canvas_cleared = true;
        self.paint_dirty = true;
    }

    /// Snap rectangle edges to a grid of `scale` device pixels per logical
    /// pixel (`None` for unsnapped), as a canvas at `devicePixelRatio` wants
    /// for crisp edges.
    pub(crate) fn set_pixel_scale(&mut self, scale: Option<f32>) {
        self.pixel_scale = scale.and_then(|scale| craft_flat::declare::PixelScale::new(crate::math::factor(scale)));
        self.scale = scale.filter(|scale| scale.is_finite() && *scale > 0.0).unwrap_or(1.0);
        frame::set_frame_scale(self.scale);
        self.stale.invalidate_distances();
        self.layout_dirty = true;
        self.invalidate_all();
    }
}

impl Graph<'_> {
    /// Rectangles moved (a layout or a scroll): extents need a new paint.
    pub(crate) fn geometry_changed(&mut self) {
        self.geometry_epoch += 1;
    }

    /// A layout pass starts, if one is due: the window it lays out in.
    pub(crate) fn pass_begin(&mut self) -> Option<Xy<craft_flat::declare::Lu>> {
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
        let computed = self.tree.publish(rects.into_iter().map(|(el, (old, new))| (el, old, new)).collect(), shifted);
        self.pass_end(computed);
    }

    /// A layout pass's end: the rectangles it computed counted, anchored
    /// overlays placed (which may make another pass due).
    pub(crate) fn pass_end(&mut self, computed: usize) {
        self.passes += 1;
        self.tools.work.layout += computed as u64;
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
    /// Scroll the bytes of a newly edited text range into view.
    RevealText(El, usize, usize),
}

impl Graph<'_> {
    /// Ask for `request` after the next layout. A newer request of the
    /// same kind for the same element replaces the older; reveals keep only
    /// the last (focus moved on).
    pub(crate) fn after_layout(&mut self, request: AfterLayout) {
        self.after_layout.retain(|r| match (r, &request) {
            (AfterLayout::ScrollTo(a, _), AfterLayout::ScrollTo(b, _)) => a != b,
            (AfterLayout::Reveal(_), AfterLayout::Reveal(_)) => false,
            (AfterLayout::RevealText(a, ..), AfterLayout::RevealText(b, ..)) => a != b,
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
    pub(super) fn run_after_layout(&mut self) {
        let mut requests = core::mem::take(&mut self.after_layout);
        requests.sort_by_key(|r| match r {
            AfterLayout::ScrollTo(..) => 0,
            AfterLayout::Reveal(_) => 1,
            AfterLayout::RevealText(..) => 2,
        });
        for request in requests {
            match request {
                AfterLayout::ScrollTo(el, offset) => {
                    let current = self.data(el).and_then(|data| data.scroll()).map_or((0.0, 0.0), |scroll| scroll.offset);
                    crate::events::scroll_by(self, el, (offset.0 - current.0, offset.1 - current.1));
                }
                AfterLayout::Reveal(el) => self.reveal(el),
                AfterLayout::RevealText(container, from, to) => {
                    if let Some(text) = self.first_text_child(container)
                        && let Some(bounds) = self.text_selection(text, from, to).into_iter().reduce(|a, b| a.union(&b))
                    {
                        self.reveal_bounds(text, bounds);
                    }
                }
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
