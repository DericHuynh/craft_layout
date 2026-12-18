//! Switches and counters for looking into the engine while developing it:
//! what a frame did (`Work`), where elements were made (`record_sites`),
//! warnings the engine logged, and toggles for the compositor.

pub use crate::graph::{Update, UpdateKind, Work, flash_updates, record_sites, set_clips_cut, set_compositing, set_flash_updates, set_pixel_moves, take_updates};
pub use crate::log::take_warnings;

/// Records which condition layers apply to each element, for
/// `Harness::inspect`.
pub fn set_record_layers(on: bool) { crate::condition::set_record_layers(on) }

/// Times each stage of a frame on this thread (settle, layout, paint and
/// their parts), for `take_stages`.
#[cfg(feature = "std")]
pub use craft_scene::stages::set_stages;
/// This thread's wall time per stage since the last take: name,
/// milliseconds, spans.
#[cfg(feature = "std")]
pub use craft_scene::stages::take_stages;

/// Shapes `n` sentences not shaped before together
/// (`TextSystem::prepare`), in a text system kept for these calls:
/// milliseconds. For measuring how shaping scales with
/// `craft_scene::set_threads`.
#[cfg(feature = "std")]
#[doc(hidden)]
pub fn __shape_batch_ms(n: usize) -> f64 {
    std::thread_local! {
        static SYSTEM: core::cell::RefCell<(crate::text::TextSystem, usize)> = core::cell::RefCell::new((crate::text::TextSystem::new(), 0));
    }
    SYSTEM.with(|system| {
        let (text, round) = &mut *system.borrow_mut();
        *round += 1;
        let strings: alloc::vec::Vec<alloc::string::String> = (0..n).map(|i| alloc::format!("Message {i} of round {round}: the quarterly report is ready for review, {} items", i * 7)).collect();
        let format = crate::text::TextFormat::default();
        let texts: alloc::vec::Vec<(&str, crate::text::TextFormat, &[(u32, u32)])> = strings.iter().map(|s| (s.as_str(), format, &[][..])).collect();
        let start = std::time::Instant::now();
        text.prepare(&texts);
        start.elapsed().as_secs_f64() * 1e3
    })
}

#[cfg(feature = "inspector")]
mod inspector;
#[cfg(feature = "inspector")]
pub(crate) use inspector::{Observation, observe, report};
