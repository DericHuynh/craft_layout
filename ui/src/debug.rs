//! Switches and counters for looking into the engine while developing it:
//! what a frame did (`Work`), where elements were made (`record_sites`),
//! warnings the engine logged, and toggles for the compositor.

pub use crate::graph::{Update, UpdateKind, Work, flash_updates, record_sites, set_clips_cut, set_compositing, set_flash_updates, set_pixel_moves, take_updates};
pub use crate::log::take_warnings;

/// Records which condition layers apply to each element, for
/// `Harness::inspect`.
pub fn set_record_layers(on: bool) { crate::condition::set_record_layers(on) }
