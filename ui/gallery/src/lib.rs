//! A gallery of craft_ui patterns, as one app with a page per pattern:
//!
//! - **Dashboard**: a responsive grid (a container query), animated values,
//!   a canvas chart, and a subtree with its own theme.
//! - **Tasks**: a store edited in place, a keyed list, derived counts and
//!   filters, and an input that adds on Enter.
//! - **Data**: async values behind `loading`, refetches shown with
//!   `is_pending`, a failing request caught by `show` over a `Result`, and an optimistic
//!   action.
//! - **Overlays**: a popover menu, tooltips and a hover card.
//! - **Lists**: 10,000 rows in a virtual list, filtered as you type, laid
//!   out by a density read from context.
//!
//! State lives in scopes and is handed around by reference: nothing is
//! cloned to be shared, and nothing outlives what it belongs to.
#![cfg_attr(all(target_arch = "wasm32", not(feature = "gpu")), no_std)]
// The pages' message enums are long; their macros recurse once per variant.
#![recursion_limit = "2048"]
// And their checks for repeated texts compare every pair at compile time,
// which outruns the compiler's patience for a long one (`StoryMsg`).
#![allow(long_running_const_eval)]

extern crate alloc;

/// `v` rounded half away from zero: `f32::round`, which `no_std` builds
/// (the gallery without `gpu`) lack.
pub(crate) fn round(v: f32) -> f32 { libm::roundf(v) }

mod app;
mod icons;
mod pages;
mod stories;
pub mod explorer;
pub mod testing;
mod themes;
mod ui;
pub mod tests;

pub use app::{GalleryMessage, Page, ShellMsg, app};
pub use stories::{Story, StoryMsg, Arg, story_messages};
pub use themes::{FlashScope, Preset, Scope, ThemeIds, ThemeMsg};
pub use pages::controls::ControlsMsg;
pub use pages::notebook::Nb;
pub use pages::design::Ds;

/// Lookups over the gallery's semantic tree, shared by its Rust tests and
/// its `craft_ui_script` scripts: the same function finds the same element
/// in-process and over CDP or a socket.
pub mod lookups {
    use crate::{ControlsMsg, GalleryMessage};
    use craft_ui::a11y::{Role, Semantic};

    /// The Controls page's "Airplane mode" switch.
    pub fn airplane_switch(tree: &Semantic<GalleryMessage>) -> Option<&Semantic<GalleryMessage>> {
        tree.find(|node| node.role == Role::Switch && node.label.message() == Some(&GalleryMessage::Controls(ControlsMsg::Airplane)))
    }
}

#[cfg(target_arch = "wasm32")]
craft_ui::export_app!(app);

/// The WebGPU renderer's exports (`craft_gpu_attach`, `craft_gpu_frame`).
#[cfg(all(target_arch = "wasm32", feature = "gpu"))]
pub use craft_ui_gpu::web::{craft_gpu_attach, craft_gpu_frame, craft_gpu_frames, craft_gpu_options, craft_gpu_stats};

#[cfg(all(target_arch = "wasm32", not(feature = "gpu")))]
#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

// Debug dependencies already link std for diagnostics. Use its panic
// handler in those builds and keep the standalone release module no_std.
#[cfg(all(target_arch = "wasm32", not(feature = "gpu"), debug_assertions))]
extern crate std;

#[cfg(all(target_arch = "wasm32", not(feature = "gpu"), not(debug_assertions)))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}
