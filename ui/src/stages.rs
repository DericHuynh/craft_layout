//! Wall time per named stage of a frame: craft_scene's timer, shared so
//! one take reports both crates' stages.

pub(crate) use craft_scene::stages::span;

/// Adds `n` to the count named `name` (shown as its total).
#[cfg(feature = "std")]
pub(crate) fn count(name: &'static str, n: usize) { craft_scene::stages::add(name, n as f64) }
#[cfg(not(feature = "std"))]
#[allow(dead_code)]
pub(crate) fn count(_: &'static str, _: usize) {}
