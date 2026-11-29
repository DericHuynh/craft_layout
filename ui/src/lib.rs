//! craft_ui: a GPUI-style UI framework with SolidJS 2.0 reactivity, styled
//! with GPUI's Tailwind-named builder methods and laid out by craft_layout.
//!
//! Elements are nodes of craft_layout's layout graph, each carrying its
//! visual data as the node's context; there is no separate element tree.
//! Text is shaped with HarfBuzz rules ([`text`]), and a frame is a [`paint::Scene`]
//! of quads, glyph runs, paths and clips. On the web, [`web`] draws scenes
//! into one `<canvas>` (see `web/craft-canvas.js` and `wasm-demo`).
//!
//! Frames repaint only what changed. Each element caches its paint
//! operations with device-pixel footprints, glyph by glyph; a frame diffs
//! the changed elements' operations and damages only what differs, leaving
//! out what an unchanged opaque fill covers and the interior a resized solid
//! fill keeps. Scrolling moves a container's cached content. Each damage
//! rectangle replays just the operations meeting it ([`damage`], [`Frame`]).
//! Verus proves this equals a full repaint (`proofs/repaint.rs`), given
//! premises that `web::WebApp::check_frames` and `wasm-demo/www/pixels.html`
//! check.
//!
//! The crate is `no_std` + `alloc`. The default `std` feature adds
//! thread-local runtimes (so tests run in parallel), stderr diagnostics and
//! SVG files from the harness; `font-inter` (default) bundles Inter. Build
//! for the web with `--no-default-features --features font-inter --target
//! wasm32-unknown-unknown`. The `compact` feature trades some layout speed
//! on deep trees for less code (see craft_layout's `compact`).
//!
//! # Unsafe code
//!
//! Only the reactive kernel uses `unsafe`: scope arenas and the lifetimes
//! erased into them (`reactive`, whose `attach` module states what the
//! graph may keep), the no_std thread-local (`local`), and the one cast in
//! `View::mount_with`. Everything else is checked by the compiler; the lint
//! below keeps it so.

#![no_std]
#![deny(unsafe_code)]

#[macro_use]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

/// The `alloc` items std's prelude would provide.
#[allow(unused_imports)]
pub(crate) mod alloc_prelude {
    pub(crate) use alloc::borrow::ToOwned;
    pub(crate) use alloc::boxed::Box;
    pub(crate) use alloc::string::{String, ToString};
    pub(crate) use alloc::vec::Vec;
}

#[macro_use]
#[allow(unsafe_code)]
mod local;
mod log;
pub mod platform;
pub mod damage;
pub(crate) mod memory;
mod hit;
mod extent;
mod invalidation;
mod keyed;
mod zorder;
mod virtual_window;
mod scope;
mod notify_rounds;
mod tween;
mod animate;
mod plan;
mod prune;
mod routing;
mod space;
mod walk;
mod wire;
mod math;
mod simd;

pub use log::take_warnings;

pub mod a11y;
pub mod app;
pub mod editing;
pub mod components;
mod graph;
pub mod events;
pub mod paint;
#[allow(unsafe_code)]
pub mod reactive;
pub mod style;
pub mod text;
pub mod theme;
pub mod view;
pub mod web;

pub use graph::{Frame, Placement, viewport};

pub mod prelude {
    pub use crate::app::{Harness, Target, animation_time, settle};
    pub use crate::graph::{Placement, viewport};
    pub use crate::events::{ClickEvent, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, WheelEvent};
    pub use crate::paint::{Bounds, Canvas};
    pub use crate::reactive::*;
    pub use crate::style::palette::tw;
    pub use crate::style::{Color, Fill, FontWeight, Length, Rgba, StyleRefinement, Styled, StyledExt, TextAlign, linear_gradient, px, relative, rgb, rgba};
    pub use crate::theme::{Theme, colors, set_theme, theme, theme_scope, toggle_dark};
    pub use crate::view::{
        Div, ElementRef, FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Prop, ScrollHandle, Text, View, button, canvas, div, dynamic, errored,
        for_each, h_flex, loading, portal, provide, repeat, scoped, show, switch, text, v_flex, virtual_list,
    };
}
