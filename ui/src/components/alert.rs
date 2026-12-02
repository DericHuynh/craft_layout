//! An alert's kinds ([`AlertVariant`]), for `rx::components::Alert` and
//! notifications.

#[allow(unused_imports)]
use crate::alloc_prelude::*;

use super::icon::{ IconName};

use crate::style::{Color};
use crate::theme::colors;


crate::open_enum! {
/// What kind of message an alert is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertVariant in alert_variant_views {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}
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
