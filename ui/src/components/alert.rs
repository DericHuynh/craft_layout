//! An alert's kinds ([`AlertVariant`]), for `rx::components::Alert` and
//! notifications.

#[allow(unused_imports)]
use crate::alloc_prelude::*;

use super::icon::{ IconName};

use crate::style::{Color};
use crate::theme::colors;
use crate::open_enum;


/// What kind of message an alert is.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertVariant {
    /// Information.
    #[default]
    Info,
    /// Something went well.
    Success,
    /// Something needs attention.
    Warning,
    /// Something went wrong.
    Error,
}

impl AlertVariant {
    pub(crate) fn icon(self) -> IconName {
        match self {
            AlertVariant::Info => IconName::Info,
            AlertVariant::Success => IconName::CircleCheck,
            AlertVariant::Warning => IconName::TriangleAlert,
            AlertVariant::Error => IconName::CircleX,
        }
    }

    pub(crate) fn color(self) -> Color {
        let c = colors();
        match self {
            AlertVariant::Info => c.info,
            AlertVariant::Success => c.success,
            AlertVariant::Warning => c.warning,
            AlertVariant::Error => c.danger,
        }
    }
}
