//! craft_ui in the browser: the whole UI draws into one `<canvas>`.
//! `craft_ui::export_app!` exports it (through wasm-bindgen) to `web/craft-canvas.js`, which
//! forwards input and replays each changed frame on the canvas's 2D
//! context. `build.sh` builds it and assembles `www/`.
// Built for the browser only (`wasm32`): on the host it is empty, so a
// workspace-wide `cargo build` passes.
#![cfg(target_arch = "wasm32")]
#![no_std]

extern crate alloc;

mod showcase;

craft_ui::export_app!(showcase::app);

#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

/// Click the counter's `+` `times` times, for automated checks.
#[craft_ui::web::wasm_bindgen::prelude::wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn craft_test_clicks(times: u32) {
    for _ in 0..times {
        craft_ui::web::host::click("#Ids::Inc");
    }
}
