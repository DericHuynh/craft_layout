//! What the kit's components share with apps: their variant enums, sizes,
//! icons, notifications and the small logic the `rx` kit
//! (`crate::rx::components`) builds on. The components themselves are
//! `crate::rx::components`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
mod common;
#[doc(hidden)]
pub use common::size_views;

pub(crate) mod alert;
pub(crate) mod avatar;
pub(crate) mod button;
pub(crate) mod description_list;
pub(crate) mod dialog;
pub(crate) mod group_box;
pub(crate) mod icon;
pub(crate) mod notification;
pub(crate) mod pagination;
pub(crate) mod slider;
pub(crate) mod tabs;
pub(crate) mod tooltip;
pub(crate) mod typography;

pub use alert::AlertVariant;
pub use button::ButtonVariant;
/// A tag's look: the button variants (`Tag::with_variant`).
pub type TagVariant = ButtonVariant;
pub use common::Size;
pub use description_list::DescriptionLayout;
pub use dialog::{CloseReason, DialogEntrance, Edge};
pub use group_box::GroupBoxVariant;
pub use icon::{Glyph, IconKey, IconName, IconSet, KitIcons, SharedIcons};
pub use notification::{Notification, ToastId, ToastTransitionStatus};
pub use pagination::{MAX_ELLIPSIS_MENU_PAGES, PaginationItem, PaginationState, ellipsis_menu_pages};
pub use tooltip::tooltip_delay;
// The exhaustive views (`craft_ui::exhaustive`) of the enums above.
#[doc(hidden)]
pub use {alert::alert_variant_views, button::button_variant_views, description_list::description_layout_views, dialog::{close_reason_views, dialog_entrance_views, edge_views}, group_box::group_box_variant_views, notification::toast_transition_status_views, tabs::tab_variant_views};
pub use tabs::TabVariant;
pub use typography::{TextKind, TextTone};
