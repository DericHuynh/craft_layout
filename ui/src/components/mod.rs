//! What the kit's components share with apps: their variant enums, sizes,
//! icons, notifications and the small logic the `rx` kit
//! (`crate::rx::components`) builds on. The components themselves are
//! `crate::rx::components`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
mod common;
#[doc(hidden)]
pub use common::size_views;

pub mod alert;
pub mod avatar;
pub mod button;
pub mod description_list;
pub mod dialog;
pub mod group_box;
pub mod icon;
pub mod notification;
pub mod pagination;
pub mod slider;
pub mod tabs;
pub mod tooltip;

pub use alert::AlertVariant;
pub use button::ButtonVariant;
/// A tag's look: the button variants (`Tag::with_variant`).
pub type TagVariant = ButtonVariant;
pub use common::Size;
pub use description_list::DescriptionLayout;
pub use dialog::{CloseReason, DialogEntrance, Edge};
pub use group_box::GroupBoxVariant;
pub use icon::{Glyph, IconKey, IconName, IconSet, KitIcons, SharedIcons};
pub use notification::{Notification, ToastId};
pub use pagination::{PaginationItem, PaginationState};
pub use tabs::TabVariant;
