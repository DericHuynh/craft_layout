//! What the tests share: `craft_flat`'s declarations as `LayoutTree`'s
//! parameters, and the content `LayoutTree` measures.
#![allow(dead_code)]

use craft_flat::Len;
use craft_layout::Lu;

pub fn lu(v: Len) -> Lu { Lu::from_units(v) }

#[allow(unused_imports)]
pub use craft_flat::layout_params::{arrange_of, params};

/// What `LayoutTree` measures, and how: the oracle's.
#[allow(unused_imports)]
pub use craft_flat_oracle::{measure, Content};
