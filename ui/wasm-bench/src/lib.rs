//! Exports for `bench.mjs`: mount a UI, then run frames of one kind each
//! call. The UIs match `compare-gpui`'s list and a text-heavy variant.
// Built for the browser only (`wasm32`): on the host it is empty, so a
// workspace-wide `cargo build` passes.
#![cfg(target_arch = "wasm32")]
#![no_std]

extern crate alloc;

use alloc::format;
use craft_ui::web::wasm_bindgen::prelude::wasm_bindgen;
use alloc::vec::Vec;
use craft_ui::events::{Modifiers, MouseButton};
use craft_ui::prelude::{Names, kind};
use craft_ui::prelude::*;
use craft_ui::rx::button;
use craft_ui::style::rgb;
use craft_ui::web::{Global, WebApp, encode};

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

/// The toolbar button's id.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Bump;
impl Names<kind::Id> for Bump {}

static APP: Global<Option<WebApp>> = Global::new(|| None);
// The two values the driver changes without input: host state the UI reads.
static TARGET: Global<Option<HostCell<i32>>> = Global::new(|| None);
static VISIBLE: Global<Option<HostCell<i32>>> = Global::new(|| None);
static NOW: Global<f64> = Global::new(|| 0.0);
static WORDS: Global<Vec<u32>> = Global::new(Vec::new);

fn bump(slot: &'static Global<Option<HostCell<i32>>>) {
    slot.with(|signal| {
        if let Some(cell) = signal {
            cell.update(|v| *v += 1);
        }
    });
}

fn with_app<R>(f: impl FnOnce(&mut WebApp) -> R) -> R {
    APP.with(|app| f(app.as_mut().unwrap()))
}

fn tick() -> f64 {
    NOW.with(|now| {
        *now += 16.0;
        *now
    })
}

const LOREM: &str = "Shaped text wraps at break opportunities and every glyph is placed from the font's advances, \
    kerning and marks, so long paragraphs exercise placement and encoding.";

#[view]
fn list<'b>(cx: &mut Ui<'b>, n: usize, paragraphs: bool) {
    let (target, visible) = (n / 2, 3.min(n - 1));
    let (target_value, visible_value) = (HostCell::new(0), HostCell::new(0));
    let (target_reader, visible_reader) = (target_value.clone(), visible_value.clone());
    TARGET.with(|slot| *slot = Some(target_value));
    VISIBLE.with(|slot| *slot = Some(visible_value));
    column()
        .child(
            row().h_10().px_2().items_center().child(
                button()
                    .id(Bump)
                    .w_24()
                    .h_8()
                    .rounded_md()
                    .bg(rgb(0x18181b))
                    .text_color(rgb(0xffffff))
                    .child(label(Text::untranslated("Bump")))
                    .on(Click, move |_, _| bump(&TARGET)),
            ),
        )
        .child(column().children((0..n).map(|i| {
            // Each row's value is its own cell; two are the host's.
            let own = cx.input(0);
            let (target_reader, visible_reader) = (target_reader.clone(), visible_reader.clone());
            let value = move |cx: &Ctx<'b>| match i {
                _ if i == target => target_reader.get(cx),
                _ if i == visible => visible_reader.get(cx),
                _ => cx[own],
            };
            let row = row().items_center()
                .gap_2()
                .px_3()
                .py_1()
                .border_b_1()
                .border_b_color(rgb(0xe5e5e5))
                .child(column().child(label(Text::data(&format!("Item {i}")))).flex_1())
                .child(text(move |cx| Text::data(format!("{}", value(cx)))))
                .child(column().px_2().rounded_md().bg(rgb(0xf4f4f5)).child(label(Text::untranslated("tag"))));
            if paragraphs {
                column().child(row).child(column().px_3().pb_2().text_sm().child(label(Text::data(LOREM))))
            } else {
                row.h_8()
            }
        }).collect::<Vec<_>>()))
}

/// Mount `n` rows (with a wrapped paragraph each when `paragraphs`), snap to
/// `pixel_scale` device pixels when positive, and draw the first frame.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_mount(n: u32, paragraphs: u32, pixel_scale: f32) {
    let paragraphs = paragraphs != 0;
    APP.with(|app| *app = None);
    craft_ui::text::clear_caches();
    let mut app = WebApp::rx(1024.0, 768.0, move |cx| list(cx, n as usize, paragraphs));
    if pixel_scale > 0.0 {
        app.set_pixel_scale(pixel_scale);
    }
    let _ = app.frame(tick());
    APP.with(|slot| *slot = Some(app));
}

/// Mount `n` rows inside a 700-pixel scroll container, snapped to
/// `pixel_scale`, and draw the first frame.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_mount_scroll(n: u32, pixel_scale: f32) {
    APP.with(|app| *app = None);
    craft_ui::text::clear_caches();
    let mut app = WebApp::rx(1024.0, 768.0, move |cx| column().child(column().h(px(700.0)).overflow_y_scroll().child(list(cx, n as usize, false))).into());
    if pixel_scale > 0.0 {
        app.set_pixel_scale(pixel_scale);
    }
    let _ = app.frame(tick());
    APP.with(|slot| *slot = Some(app));
}

/// Scroll the container 40 pixels down, then draw the frame.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_scroll() -> usize {
    with_app(|app| {
        app.wheel(300.0, 300.0, 0.0, 40.0, Modifiers::default());
        app.frame(tick()).map_or(0, <[u32]>::len)
    })
}

/// Click the toolbar button, then draw the frame. Returns its words.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_click() -> usize {
    let (x, y) = (50.0, 20.0);
    with_app(|app| {
        app.pointer_move(x, y, Modifiers::default());
        app.pointer_down(x, y, MouseButton::Left, Modifiers::default());
        app.pointer_up(x, y, MouseButton::Left, Modifiers::default());
        app.frame(tick()).map_or(0, <[u32]>::len)
    })
}

/// Change the middle row's value without input, then draw the frame.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_update() -> usize {
    bump(&TARGET);
    with_app(|app| app.frame(tick()).map_or(0, <[u32]>::len))
}

/// `bench_click`, repainting the whole canvas instead of what changed.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_click_full() -> usize {
    let (x, y) = (50.0, 20.0);
    with_app(|app| {
        app.pointer_move(x, y, Modifiers::default());
        app.pointer_down(x, y, MouseButton::Left, Modifiers::default());
        app.pointer_up(x, y, MouseButton::Left, Modifiers::default());
        app.repaint_all();
        app.frame(tick()).map_or(0, <[u32]>::len)
    })
}

/// `bench_update`, repainting the whole canvas instead of what changed.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_update_full() -> usize {
    bump(&TARGET);
    with_app(|app| {
        app.repaint_all();
        app.frame(tick()).map_or(0, <[u32]>::len)
    })
}

/// Change row 3's value (on screen), then draw the frame.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_update_visible() -> usize {
    bump(&VISIBLE);
    with_app(|app| app.frame(tick()).map_or(0, <[u32]>::len))
}

/// `bench_update_visible`, repainting the whole canvas.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_update_visible_full() -> usize {
    bump(&VISIBLE);
    with_app(|app| {
        app.repaint_all();
        app.frame(tick()).map_or(0, <[u32]>::len)
    })
}

/// Resize the window, then draw the frame.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_resize(width: f32) -> usize {
    with_app(|app| {
        app.resize(width, 768.0);
        app.frame(tick()).map_or(0, <[u32]>::len)
    })
}

/// Build the scene without changes: the paint traversal alone.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_paint() -> usize {
    with_app(|app| app.harness().paint().len())
}

/// Build and encode the scene: what a frame hands the canvas.
#[wasm_bindgen(wasm_bindgen = craft_ui::web::wasm_bindgen)]
pub fn bench_paint_encode() -> usize {
    let scene = with_app(|app| app.harness().paint());
    WORDS.with(|words| {
        words.clear();
        let mut icons = Vec::new();
        encode(&scene, craft_ui::style::Rgba::WHITE, words, &mut icons);
        words.len()
    })
}
