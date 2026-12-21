//! craft_ui scenes on the GPU, through wgpu (WebGPU in the browser).
//!
//! The renderer draws a frame's damage straight into a texture that keeps
//! its pixels: each damage rectangle is a scissored pass that clears it and
//! replays the operations meeting it, as the 2D canvas renderer does
//! (`web/craft-canvas.js`). Coverage is analytic per pixel: exact box
//! coverage on axis-aligned edges, distances on corners and under rotation,
//! a Gaussian for shadows, and the Scanline Sweeper (Rook 2026) for glyphs,
//! filled icons and paths, from outlines prepared by
//! `craft_ui::render::outline` (verified monotonic decomposition and bands).
//!
//! Each renderer caches glyph coverage on its device. The atlas is a
//! disposable acceleration layer over the outline store. Its 1024 cells
//! hold up to 32 by 32 pixels each in one 4 MiB R32Float texture, allocated
//! on the first miss. Integer translations, recoloring, opacity and clips
//! reuse coverage. Different subpixel positions or transforms get distinct
//! entries. Larger glyphs and overflow draw directly with the same shader.
//! After two submissions that fill masks without a single hit, new entries
//! need a second request for admission. This avoids churn during animations.
//! See [`Renderer::glyph_cache_stats`] and [`Renderer::set_glyph_cache`].
//!
//! A pixel's value depends only on its position and the operations over it,
//! so an incremental frame equals a full repaint.

mod atlas;
mod composite;
mod encode;
mod outlines;
mod renderer;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use atlas::GlyphCacheStats;
pub use composite::{CompositeStats, Compositor};
pub use encode::set_culling;
pub use renderer::{FORMAT, Renderer, Stats, frame_texture};
pub use wgpu;

#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
#[cfg(not(target_arch = "wasm32"))]
pub use offscreen::{Gpu, Target, save_png};
