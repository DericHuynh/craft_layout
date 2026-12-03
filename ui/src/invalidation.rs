//! What a change to an element's paint inputs requires of the next frame,
//! verified with Verus (`ui/proofs/repaint.rs` includes this file).
//!
//! Each paint input belongs to a change class. `reads` states which of the
//! frame's readers consult each class: the element's own segment
//! (`compute_segment`), what its children inherit (`Inherited::child`),
//! where its children land (`child_place`), its position in paint order
//! (`paint_order`), and where its descendants may paint (its clip). Each
//! reader needs a frame flag: a new segment, the subtree's, the clip
//! region's damage, or the old and new extents' damage. `flags_for` is
//! verified to give every flag the classes of a change need.
//!
//! Inputs can only be written through `graph::inputs::Watched::set`, which
//! returns a `#[must_use]` `Change`; `Graph::note` turns it into these
//! flags. So every write reaches the frame with what it needs.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Frame flags: what a dirty element needs at the next frame.
pub mod dirty {
    #[cfg(verus_keep_ghost)]
    use vstd::prelude::*;

    /// Its own segment.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const OWN: u8 = 1;
    /// Its subtree's segments: what it passes down changed.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const SUBTREE: u8 = 2;
    /// Its clip region, as of the frame: what its children show moved.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const REGION: u8 = 4;
    /// Its extent, as of the frame: it moved in paint order, or where its
    /// descendants may paint changed.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const FORCE: u8 = 8;
    /// Every queuing since its last paint was a layout move: its segment
    /// may be its old one moved (`frame::Graph::moved_segment`). Set only
    /// by `take_moved`; any other queuing clears it.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const MOVED: u8 = 16;
}

/// Change classes, one bit each.
pub mod class {
    #[cfg(verus_keep_ghost)]
    use vstd::prelude::*;

    /// Style read by the element's own operations alone (fills, borders,
    /// shadows, rings, padding, colors it does not pass down).
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const VISUAL: u32 = 1;
    /// Its text and shaped lines.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TEXT: u32 = 2;
    /// Style its children inherit too (text style, opacity).
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const INHERITED: u32 = 4;
    /// Whether it shows (hidden, display, visibility).
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const VISIBILITY: u32 = 8;
    /// Its corner radii: its own operations and its clip's shape.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RADIUS: u32 = 16;
    /// Whether it clips its children.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const CLIP: u32 = 32;
    /// Its scroll offset.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const SCROLL: u32 = 64;
    /// Whether it scrolls (and so clips).
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const SCROLL_SETUP: u32 = 128;
    /// Its z-index.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const Z: u32 = 256;
    /// Its position among its siblings.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const ORDER: u32 = 512;
    /// Its layout rectangle.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const LAYOUT: u32 = 1024;
    /// It was created, or its icon or canvas drawing changed.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const CREATED: u32 = 2048;
}

#[cfg(verus_keep_ghost)]
verus! {

/// The frame's readers of paint inputs.
pub open spec fn reads_segment(c: u32) -> bool {
    c & (class::VISUAL | class::TEXT | class::INHERITED | class::VISIBILITY | class::RADIUS | class::CLIP
        | class::SCROLL_SETUP | class::LAYOUT | class::CREATED) != 0
}

pub open spec fn reads_inherited(c: u32) -> bool {
    c & (class::INHERITED | class::VISIBILITY) != 0
}

pub open spec fn reads_place(c: u32) -> bool {
    c & (class::RADIUS | class::CLIP | class::SCROLL | class::SCROLL_SETUP | class::LAYOUT) != 0
}

pub open spec fn reads_order(c: u32) -> bool {
    c & (class::Z | class::ORDER) != 0
}

pub open spec fn reads_reach(c: u32) -> bool {
    c & (class::CLIP | class::SCROLL_SETUP) != 0
}

/// The flags a change of classes `c` needs.
pub open spec fn needs(c: u32, flags: u8) -> bool {
    &&& reads_segment(c) ==> flags & dirty::OWN != 0
    &&& reads_inherited(c) ==> flags & (dirty::OWN | dirty::SUBTREE) == (dirty::OWN | dirty::SUBTREE)
    &&& reads_place(c) ==> flags & dirty::REGION != 0
    &&& (reads_order(c) || reads_reach(c)) ==> flags & (dirty::OWN | dirty::FORCE) == (dirty::OWN | dirty::FORCE)
}

} // verus!

#[cfg(verus_keep_ghost)]
verus! {

/// `flags` has every bit of `f`.
pub open spec fn has(flags: u8, f: u8) -> bool {
    flags & f == f
}

proof fn or_keeps(a: u8, b: u8, f: u8)
    ensures has(a, f) ==> has(a | b, f), has(b, f) ==> has(a | b, f),
{
    assert(a & f == f ==> (a | b) & f == f) by (bit_vector);
    assert(b & f == f ==> (a | b) & f == f) by (bit_vector);
}

proof fn bits()
    ensures has(1, 1), has(3, 1), has(3, 2), has(3, 3), has(4, 4), has(9, 1), has(9, 8), has(9, 9),
{
    assert(1u8 & 1u8 == 1u8) by (bit_vector);
    assert(3u8 & 1u8 == 1u8 && 3u8 & 2u8 == 2u8 && 3u8 & 3u8 == 3u8) by (bit_vector);
    assert(4u8 & 4u8 == 4u8) by (bit_vector);
    assert(9u8 & 1u8 == 1u8 && 9u8 & 8u8 == 8u8 && 9u8 & 9u8 == 9u8) by (bit_vector);
}

} // verus!

/// The frame flags a change of classes `c` needs.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(flags => ensures needs(c, flags), no_unwind))]
pub fn flags_for(c: u32) -> u8 {
    let segment = c & (class::VISUAL | class::TEXT | class::INHERITED | class::VISIBILITY | class::RADIUS | class::CLIP | class::SCROLL_SETUP | class::LAYOUT | class::CREATED) != 0;
    let inherited = c & (class::INHERITED | class::VISIBILITY) != 0;
    let place = c & (class::RADIUS | class::CLIP | class::SCROLL | class::SCROLL_SETUP | class::LAYOUT) != 0;
    let order = c & (class::Z | class::ORDER) != 0 || c & (class::CLIP | class::SCROLL_SETUP) != 0;
    let a: u8 = if segment { dirty::OWN } else { 0 };
    let b: u8 = if inherited { dirty::OWN | dirty::SUBTREE } else { 0 };
    let d: u8 = if place { dirty::REGION } else { 0 };
    let e: u8 = if order { dirty::OWN | dirty::FORCE } else { 0 };
    let flags = a | b | d | e;
    #[cfg(verus_keep_ghost)]
    proof! {
        bits();
        assert(dirty::OWN | dirty::SUBTREE == 3u8) by (bit_vector);
        assert(dirty::OWN | dirty::FORCE == 9u8) by (bit_vector);
        or_keeps(a, b, 1u8);
        or_keeps(a, b, 3u8);
        or_keeps(a | b, d, 1u8);
        or_keeps(a | b, d, 3u8);
        or_keeps(a | b, d, 4u8);
        or_keeps(a | b | d, e, 1u8);
        or_keeps(a | b | d, e, 3u8);
        or_keeps(a | b | d, e, 4u8);
        or_keeps(a | b | d, e, 9u8);
        assert(segment == reads_segment(c));
        assert(inherited == reads_inherited(c));
        assert(place == reads_place(c));
        assert(order == (reads_order(c) || reads_reach(c)));
        assert(segment ==> has(flags, 1u8));
        assert(inherited ==> has(flags, 3u8));
        assert(place ==> has(flags, 4u8));
        assert(order ==> has(flags, 9u8));
    }
    flags
}
