//! craft_ui scenes on the GPU, drawn by Vello through wgpu.
//!
//! [`Painter`] turns a [`Scene`] into a Vello scene: the same rounded
//! boxes, gradients, borders, shadows, rings, glyphs, paths, icons and
//! clips that `web/craft-canvas.js` draws with the 2D canvas, with the same
//! geometry. [`Gpu`] renders it to a surface. In the browser, [`web`] binds
//! both to a canvas through WebGPU.

mod paint;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use paint::Painter;

#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
#[cfg(not(target_arch = "wasm32"))]
pub use offscreen::{Gpu, Target, save_png};
/// The native renderer's version of `vello::wgpu`, for windows that share its device.
#[cfg(not(target_arch = "wasm32"))]
pub use vello::wgpu;
