//! Components after GPUI-Kit's: the same names and builders, on craft_ui's
//! run-once reactive model.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
mod common;
#[doc(hidden)]
pub use common::size_views;

pub mod alert;
pub mod avatar;
pub mod breadcrumb;
pub mod collapsible;
pub mod description_list;
pub mod dialog;
pub mod empty;
pub mod group_box;
pub mod notification;
pub mod pagination;
pub mod tabs;
pub mod checkbox;
pub mod progress;
pub mod radio;
pub mod slider;
pub mod badge;
pub mod button;
pub mod icon;
pub mod kbd;
pub mod label;
pub mod link;
pub mod menu;
pub mod popover;
pub mod select;
pub mod separator;
pub mod spinner;
pub mod tag;
pub mod text_input;
pub mod tooltip;

pub use alert::{Alert, AlertVariant};
pub use avatar::{Avatar, AvatarGroup};
pub use breadcrumb::{Breadcrumb, BreadcrumbItem};
pub use collapsible::{Accordion, AccordionItem, Collapsible};
pub use dialog::{AlertDialog, CloseReason, Dialog, DialogEntrance, Edge, Sheet};
pub use description_list::{DescriptionItem, DescriptionLayout, DescriptionList};
pub use empty::Empty;
pub use group_box::{GroupBox, GroupBoxVariant};
pub use notification::{Notification, Notifications, ToastId, ToastManager, ToastMotion, ToastOptions, ToastTransitionStatus, Toaster, Toasts};
pub use pagination::{Pagination, PaginationItem, PaginationState};
pub use tabs::{Tab, TabBar, TabVariant};
pub use checkbox::{Checkbox, Switch};
pub use progress::Progress;
pub use radio::{Radio, RadioGroup};
pub use slider::Slider;
pub use badge::Badge;
pub use button::{Button, ButtonGroup, ButtonVariant, Toggle};
pub use common::{Disableable, Selectable, Sizable, Size};
pub use icon::{Glyph, Icon, IconKey, IconName, IconSet, KitIcons, SharedIcons, with_icons, with_icons_as};
pub use kbd::Kbd;
pub use label::Label;
pub use link::Link;
pub use menu::{ContextMenu, DropdownMenu, MenuItem, PopupMenu};
pub use text_input::{TextInput, selectable_text};
pub use popover::{OverlayState, Popover};
pub use select::Select;
pub use separator::Separator;
pub use spinner::{Shimmer, Skeleton, Spinner};
pub use tag::Tag;
pub use tooltip::{HoverCard, Tooltip, TooltipExt};
