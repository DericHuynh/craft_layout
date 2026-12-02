//! A description list's layouts ([`DescriptionLayout`]).

#[allow(unused_imports)]
use crate::alloc_prelude::*;





crate::open_enum! {
/// How a description list places a label beside or above its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DescriptionLayout in description_layout_views {
    #[default]
    Horizontal,
    Vertical,
}
}
