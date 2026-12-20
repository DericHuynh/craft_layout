//! The interface for render backends: what a frame hands a renderer
//! (`Frame`, `LayerFrame`, a `Scene` of `PaintOp`s), the damage and tile
//! arithmetic the compositor works in, and the glyph outlines and sweeps
//! the GPU renderer draws text with. `craft_ui_gpu`, `craft_ui_desktop` and
//! the software renderer (`soft`) are built on it; an app does not need it.

pub use crate::graph::{Composite, Frame, LayerFrame, LayerTransform, PixelMove};
pub use crate::paint::{Backend, Open, PaintOp, PathCommand, Scene, corner_radii, to_svg, within_corners, within_shape};

/// Damage: the window's changed area as a short list of rectangles.
pub mod damage { pub use crate::damage::*; }
/// The tiles layers are drawn in, and which to keep as a layer scrolls.
pub mod tiles { pub use crate::tiles::*; }
/// Rounded and shaped rectangles: containment, support and boundaries.
pub mod shape { pub use crate::shape::*; }
/// A software renderer, a line at a time, for small screens.
pub mod soft { pub use crate::soft::*; }
/// Glyph outlines as the GPU renderer's records.
pub mod outline { pub use crate::text::outline::*; }
/// The quadratic pieces glyph outlines are swept in.
pub mod sweep { pub use crate::text::sweep::*; }
#[doc(hidden)]
pub mod cull { pub use crate::cull::*; }
#[doc(hidden)]
pub mod layer_routing { pub use crate::layer_routing::*; }
