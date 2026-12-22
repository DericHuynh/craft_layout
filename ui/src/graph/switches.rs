//! Developer switches of the UI thread: update flashes, pixel moves, clip
//! cutting, compositing and build-site recording.
//!
//! Invariants:
//! - Each switch is UI-local (`ui_local!`), not per window, and changes only
//!   what a frame records or how it is delivered, never what the canvas
//!   ends up showing: the frame checker holds a frame with moves or layers
//!   to the full repaint it stands for.
//! - `take_last_updates` leaves the updates for `take_updates`: the frame
//!   checker's flash premise reads them without taking them from the host.

use super::*;

crate::local::app_local! {
    pub(super) static COMPOSITING: core::cell::Cell<bool> = core::cell::Cell::new(false);
    pub(super) static CLIPS_CUT: core::cell::Cell<bool> = core::cell::Cell::new(false);
    pub(super) static PIXEL_MOVES: core::cell::Cell<bool> = core::cell::Cell::new(pixel_moves_by_default());
    pub(super) static FLASH_UPDATES: core::cell::Cell<bool> = core::cell::Cell::new(false);
    pub(super) static FLASH_TURNED_ON: core::cell::Cell<bool> = core::cell::Cell::new(false);
    pub(super) static UPDATES: core::cell::RefCell<Vec<Update>> = core::cell::RefCell::new(Vec::new());
    #[cfg(feature = "std")]
    pub(super) static LAST_UPDATES: core::cell::RefCell<Vec<Update>> = core::cell::RefCell::new(Vec::new());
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
    /// The rectangle, in device pixels of the canvas.
    pub rect: crate::damage::IRect,
    /// What happened there.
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
    // Rules reading it (`env::FlashUpdates`) follow it: an app's own
    // setting for them and the host's switch are one.
    if FLASH_UPDATES.with(|cell| cell.replace(on)) != on {
        crate::rx::env::changed(crate::rx::env::Env::Settings);
        // What changed earlier in the frame they turned on in went
        // unrecorded: that frame flashes whole (`take_flash_turned_on`).
        FLASH_TURNED_ON.with(|cell| cell.set(on));
    }
    if !on {
        UPDATES.with(|u| u.borrow_mut().clear());
    }
}

/// Whether the flashes turned on since the last frame recorded them.
pub(crate) fn take_flash_turned_on() -> bool {
    FLASH_TURNED_ON.with(|cell| cell.replace(false))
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
    #[cfg(feature = "std")]
    LAST_UPDATES.with(|u| *u.borrow_mut() = updates);
}

/// The updates the last frame recorded, left for `take_updates` (the
/// frame checker's flash premise, `frame::check_flashes`).
#[cfg(feature = "std")]
pub(crate) fn take_last_updates() -> Vec<Update> {
    LAST_UPDATES.with(|u| core::mem::take(&mut *u.borrow_mut()))
}

/// `CRAFT_PIXEL_MOVES` set (a std build): pixel moves on from the start, so
/// a test suite runs with them (its frame checks then check the moves).
pub(super) fn pixel_moves_by_default() -> bool {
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
/// shifts exactly (`craft_ui_gpu`). The headless Canvas 2D wire
/// (`WebApp::frame`) carries shifts only. Pixel moves are off by default
/// and while compositing.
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

crate::local::app_local! {
    pub(super) static RECORD_SITES: core::cell::Cell<bool> = core::cell::Cell::new(false);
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
