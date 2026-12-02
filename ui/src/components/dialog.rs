//! What modals share: why one closes ([`CloseReason`]), how it comes in
//! ([`DialogEntrance`]) and a sheet's edge ([`Edge`]), for
//! `rx::components::Dialog` and `Sheet`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;











use crate::motion::Motion;



crate::open_enum! {
/// Why a modal is asked to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason in close_reason_views {
    /// Escape.
    Escape,
    /// A press on the backdrop.
    Backdrop,
    /// The close button in the corner.
    CloseButton,
    /// Cancel or OK, in an alert dialog.
    Action,
}
}

crate::open_enum! {
/// How a dialog comes in and goes out, as GPUI-Kit's `DialogEntrance`.
/// Closing plays it backwards; reduced motion shows every one at rest, and
/// [`DialogEntrance::None`] opens and closes in a single frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogEntrance in dialog_entrance_views {
    /// Slide down from the window top while fading in.
    #[default]
    SlideDown,
    /// Fade in at the final position.
    Fade,
    /// Fade in while settling from just above the final position (the
    /// theme's short motion distance).
    FadeSlide,
    /// Show at once.
    None,
}
}

impl DialogEntrance {
    /// The duration token it moves over.
    pub(crate) fn motion(self) -> Motion {
        match self {
            DialogEntrance::SlideDown => Motion::Dialog,
            DialogEntrance::Fade | DialogEntrance::FadeSlide => Motion::Normal,
            DialogEntrance::None => Motion::Instant,
        }
    }
}


crate::open_enum! {
/// Which edge a sheet comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edge in edge_views {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}
}

