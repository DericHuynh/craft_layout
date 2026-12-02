//! How long a tooltip waits before it shows.

#[allow(unused_imports)]
use crate::alloc_prelude::*;







/// The delay before a tooltip shows, in milliseconds.
/// The wait before a tooltip shows, in milliseconds: the theme's
/// `Motion::TooltipDelay` (500 by default).
pub fn tooltip_delay() -> f64 {
    crate::motion::Motion::TooltipDelay.ms()
}
