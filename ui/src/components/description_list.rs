//! A description list's layouts ([`DescriptionLayout`]).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;





/// How a description list places a label beside or above its value.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DescriptionLayout {
    /// Each label beside its value.
    #[default]
    Horizontal,
    /// Each label above its value.
    Vertical,
}
