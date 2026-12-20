//! craft_ui in the browser: the whole UI draws into one `<canvas>`.
//! `craft_ui::export_app!` exports it (through wasm-bindgen) to `web/craft-canvas.js`, which
//! forwards input and replays each changed frame on the canvas's 2D
//! context. `build.sh` builds it and assembles `www/`.
// Built for the browser only (`wasm32`): on the host it is empty, so a
// workspace-wide `cargo build` passes.
#![cfg(target_arch = "wasm32")]
#![no_std]

extern crate alloc;

#[cfg(not(feature = "triage"))]
mod showcase;

#[cfg(not(feature = "triage"))]
craft_ui::export_app!(showcase::app);

/// The Triage example, the same source its headless checks run.
#[cfg(feature = "triage")]
#[path = "../../examples/triage/app.rs"]
mod triage;

#[cfg(feature = "triage")]
#[craft_ui::view]
fn triage_app(cx: &mut craft_ui::prelude::Ui) {
    triage::bind_keys();
    let labels = craft_ui::rx::Shared::new();
    labels.insert(1, "bug");
    triage::app(cx, craft_ui::prelude::HostCell::new(true), &labels)
}

#[cfg(feature = "triage")]
craft_ui::export_app!(triage_app);

#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

// ICU uses std for debug diagnostics. As in the gallery, use its panic
// handler there and keep the standalone release build on core + alloc.
#[cfg(debug_assertions)]
extern crate std;

#[cfg(not(debug_assertions))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

/// Click the counter's `+` `times` times, for automated checks.
#[cfg(not(feature = "triage"))]
#[craft_ui::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn craft_test_clicks(times: u32) {
    for _ in 0..times {
        craft_ui::web::host::click("#Ids::Inc");
    }
}
