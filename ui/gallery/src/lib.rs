//! A gallery of craft_ui patterns, as one app with a page per pattern:
//!
//! - **Dashboard**: a responsive grid (a container query), animated values,
//!   a canvas chart, and a subtree with its own theme.
//! - **Tasks**: a store edited in place, a keyed list, derived counts and
//!   filters, and an input that adds on Enter.
//! - **Data**: async values behind `loading`, refetches shown with
//!   `is_pending`, a failing request caught by `errored`, and an optimistic
//!   action.
//! - **Overlays**: a popover menu, tooltips and a hover card.
//! - **Lists**: 10,000 rows in a virtual list, filtered as you type, laid
//!   out by a density read from context.
//!
//! State lives in scopes and is handed around by reference: nothing is
//! cloned to be shared, and nothing outlives what it belongs to.
#![cfg_attr(all(target_arch = "wasm32", not(feature = "gpu")), no_std)]

extern crate alloc;

mod app;
mod pages;
mod ui;

pub use app::gallery;

#[cfg(target_arch = "wasm32")]
craft_ui::export_app!(gallery);

/// The WebGPU renderer's exports (`craft_gpu_attach`, `craft_gpu_frame`).
#[cfg(all(target_arch = "wasm32", feature = "gpu"))]
pub use craft_ui_gpu::web::{craft_gpu_attach, craft_gpu_frame};

#[cfg(all(target_arch = "wasm32", not(feature = "gpu")))]
#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

#[cfg(all(target_arch = "wasm32", not(feature = "gpu")))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}
