//! Declarations as a host states them: a node's sizes, bounds, padding,
//! margins and position, how it arranges its children, and its shape, in
//! [`LayoutParams`]. [`crate::layout_params`] reads them into a [`Spec`](crate::Spec).
//!
//! Lengths are [`Lu`] and ratios [`Factor`], both of 1/65536 (a [`Len`](crate::Len)
//! is a `Lu`'s units). Shapes are [`crate::geometry`]'s.

mod params;
mod place;
mod units;

pub use params::*;
pub use place::{Anchor, Arrange, Pos, WindowOverflow};
pub use units::{Factor, Lu, PER_ONE, PER_PX};
pub use crate::geometry::{Containment, Fit, Linear, Outline, Transform as LayoutTransform};

use alloc::vec::Vec;

/// Physical pixels per logical pixel: published edges snap to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PixelScale(Factor);

impl PixelScale {
    /// One physical pixel per logical pixel.
    pub const ONE: Self = Self(Factor::ONE);

    /// The scale if it is positive and finite.
    pub const fn new(scale: Factor) -> Option<Self> {
        if scale.units() > 0 && scale.is_finite() { Some(Self(scale)) } else { None }
    }

    /// The number of physical pixels per logical pixel.
    pub const fn get(self) -> Factor { self.0 }
}

/// Where a grid's tracks are: each column's and row's `[start, end]`.
#[derive(Debug, Clone, PartialEq)]
pub struct GridGeometry {
    /// The tracks along X.
    pub columns: Vec<[Lu; 2]>,
    /// The tracks along Y.
    pub rows: Vec<[Lu; 2]>,
    /// The axis the grid fills first.
    pub main_axis: Axis,
}

/// What a solved layout says about a node beyond its rectangle: whether
/// its content overflows its box on an axis, and, for a wrap's item, which
/// line it lies on. Styles read them as conditions ("+3 more" badges,
/// collapsing toolbars) without measuring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayoutFacts {
    /// Its in-flow children reach outside its padded box, per axis.
    pub overflowing: [bool; 2],
    /// For an in-flow item of a wrap: its line, from 0.
    pub line: Option<u32>,
    /// For a wrap item: whether it is the first, and the last, on its line.
    pub first_in_line: bool,
    pub last_in_line: bool,
}
