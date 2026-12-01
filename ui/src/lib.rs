//! craft_ui: a GPUI-style UI framework with SolidJS 2.0 reactivity, styled
//! with GPUI's Tailwind-named builder methods and laid out by craft_layout.
//!
//! Elements are nodes of craft_layout's layout graph, each carrying its
//! visual data as the node's context; there is no separate element tree.
//! Text is shaped with HarfBuzz rules ([`text`]), and a frame is a [`paint::Scene`]
//! of quads, glyph runs, paths and clips. On the web, [`web`] draws scenes
//! into one `<canvas>` (see `web/craft-canvas.js` and `wasm-demo`).
//!
//! Frames repaint only what changed. Each element caches its paint
//! operations with device-pixel footprints, glyph by glyph; a frame diffs
//! the changed elements' operations and damages only what differs, leaving
//! out what an unchanged opaque fill covers and the interior a resized solid
//! fill keeps. Scrolling moves a container's cached content. Each damage
//! rectangle replays just the operations meeting it ([`damage`], [`Frame`]).
//! Verus proves this equals a full repaint (`proofs/repaint.rs`), given
//! premises that `web::WebApp::check_frames` and `wasm-demo/www/pixels.html`
//! check.
//!
//! The crate is `no_std` + `alloc`. The default `std` feature adds
//! thread-local runtimes (so tests run in parallel), stderr diagnostics and
//! SVG files from the harness; `font-inter` (default) bundles Inter. Build
//! for the web with `--no-default-features --features font-inter --target
//! wasm32-unknown-unknown`. The `compact` feature trades some layout speed
//! on deep trees for less code (see craft_layout's `compact`).
//!
//! # Unsafe code
//!
//! Only the reactive kernel uses `unsafe`: scope arenas and the lifetimes
//! erased into them (`reactive`, whose `attach` module states what the
//! graph may keep), the no_std thread-local (`local`), and the one cast in
//! `View::mount_with`. Everything else is checked by the compiler; the lint
//! below keeps it so.

#![no_std]
#![deny(unsafe_code)]

#[macro_use]
// Public for the macros (`cases!`, `open_enum!`), which run in other crates.
#[doc(hidden)]
pub extern crate alloc as __alloc;
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

/// The `alloc` items std's prelude would provide.
#[allow(unused_imports)]
pub(crate) mod alloc_prelude {
    pub(crate) use alloc::borrow::ToOwned;
    pub(crate) use alloc::boxed::Box;
    pub(crate) use alloc::string::{String, ToString};
    pub(crate) use alloc::vec::Vec;
    // The builder traits of containers and items (`LAYOUT.md` §2.3), and
    // the constructors of the typed containers.
    pub(crate) use crate::style::traits::*;
    pub(crate) use crate::view::{FluentBuilder, ParentElement, column, grid, overlay, row, sequence};
}

#[macro_use]
#[allow(unsafe_code)]
mod local;
mod open_enum;

/// Exhaustive views of the kit's growable enums (see [`open_enum!`]). Exempt
/// from semver: matching one opts in to breaking when the kit adds a
/// variant.
pub mod exhaustive {
    pub use crate::a11y::role_views::{Owned as Role, Ref as RoleRef};
    pub use crate::name::part_views::{Owned as Part, Ref as PartRef};
    pub use crate::theme::color_token_views::{Owned as ColorToken, Ref as ColorTokenRef};
    pub use crate::keymap::kit_action_views::{Owned as KitAction, Ref as KitActionRef};
    pub use crate::motion::motion_views::{Owned as Motion, Ref as MotionRef};
    pub use crate::a11y::state_views::{Owned as State, Ref as StateRef};
    pub use crate::events::mouse_button_views::{Owned as MouseButton, Ref as MouseButtonRef};
    pub use crate::events::key_views::{Owned as Key, Ref as KeyRef};
    pub use crate::components::button::button_variant_views::{Owned as ButtonVariant, Ref as ButtonVariantRef};
    pub use crate::components::alert::alert_variant_views::{Owned as AlertVariant, Ref as AlertVariantRef};
    pub use crate::components::tabs::tab_variant_views::{Owned as TabVariant, Ref as TabVariantRef};
    pub use crate::components::group_box::group_box_variant_views::{Owned as GroupBoxVariant, Ref as GroupBoxVariantRef};
    pub use crate::components::description_list::description_layout_views::{Owned as DescriptionLayout, Ref as DescriptionLayoutRef};
    pub use crate::components::size_views::{Owned as Size, Ref as SizeRef};
    pub use crate::components::dialog::close_reason_views::{Owned as CloseReason, Ref as CloseReasonRef};
    pub use crate::components::dialog::edge_views::{Owned as Edge, Ref as EdgeRef};
    pub use crate::components::dialog::dialog_entrance_views::{Owned as DialogEntrance, Ref as DialogEntranceRef};
    pub use crate::components::notification::toast_transition_status_views::{Owned as ToastTransitionStatus, Ref as ToastTransitionStatusRef};
    pub use crate::graph::placement_views::{Owned as Placement, Ref as PlacementRef};
    pub use crate::paint::path_command_views::{Owned as PathCommand, Ref as PathCommandRef};
    pub use crate::paint::paint_op_views::{Owned as PaintOp, Ref as PaintOpRef};
    pub use crate::style::length_views::{Owned as Length, Ref as LengthRef};
    pub use crate::style::display_views::{Owned as Display, Ref as DisplayRef};
    pub use crate::style::direction_views::{Owned as Direction, Ref as DirectionRef};
    pub use crate::style::justify_views::{Owned as Justify, Ref as JustifyRef};
    pub use crate::style::align_views::{Owned as Align, Ref as AlignRef};
    pub use crate::style::position_views::{Owned as Position, Ref as PositionRef};
    pub use crate::style::inset_views::{Owned as Inset, Ref as InsetRef};
    pub use crate::style::margin_value_views::{Owned as MarginValue, Ref as MarginValueRef};
    pub use crate::style::text_align_views::{Owned as TextAlign, Ref as TextAlignRef};
    pub use crate::style::dir_views::{Owned as Dir, Ref as DirRef};
    pub use crate::style::decoration_views::{Owned as Decoration, Ref as DecorationRef};
    pub use crate::style::transform_views::{Owned as Transform, Ref as TransformRef};
    pub use crate::style::line_height_views::{Owned as LineHeight, Ref as LineHeightRef};
    pub use crate::style::background_views::{Owned as Background, Ref as BackgroundRef};
    pub use crate::style::color_views::{Owned as Color, Ref as ColorRef};
    pub use crate::style::fill_views::{Owned as Fill, Ref as FillRef};
    pub use crate::strings::kit_message_views::{Owned as KitMessage, Ref as KitMessageRef};
    pub use crate::theme::space_token_views::{Owned as SpaceToken, Ref as SpaceTokenRef};
    pub use crate::theme::radius_token_views::{Owned as RadiusToken, Ref as RadiusTokenRef};
    pub use crate::theme::text_token_views::{Owned as TextToken, Ref as TextTokenRef};
    pub use crate::theme::font_token_views::{Owned as FontToken, Ref as FontTokenRef};
    pub use crate::condition::pref_views::{Owned as Pref, Ref as PrefRef};
    pub use crate::condition::fact_views::{Owned as Fact, Ref as FactRef};
    pub use crate::strings::locale_views::{Owned as Locale, Ref as LocaleRef};
}
mod log;
pub mod input;
pub mod keymap;
pub mod looks;
pub mod model;
pub mod recipe;
pub mod strings;
pub mod remote;
pub mod condition;
pub mod design;
pub mod inherit;
pub mod motion;
pub mod name;
pub mod platform;
pub mod url;
pub mod damage;
pub(crate) mod memory;
mod hit;
mod extent;
mod invalidation;
mod keyed;
mod zorder;
mod virtual_window;
mod scope;
mod notify_rounds;
mod tween;
mod animate;
mod plan;
mod prune;
mod routing;
mod space;
mod walk;
mod wire;
mod math;
mod simd;

pub use log::take_warnings;

pub mod a11y;
pub mod app;
pub mod editing;
pub mod components;
mod graph;
pub mod events;
pub mod paint;
#[allow(unsafe_code)]
pub mod reactive;
pub mod style;
pub mod text;
pub mod theme;
pub mod view;
pub mod web;

pub use graph::{Frame, Placement, viewport};

#[doc(hidden)]
pub mod __private {
    pub use alloc::format;
    pub use alloc::string::String;
}

pub mod prelude {
    pub use crate::app::{Harness, Target, animation_time, settle};
    pub use crate::a11y::{Role, Semantic, State};
    pub use crate::condition::{AnyContainer, ContainerQueries, Fact, Pref, choose_pref, pref, set_pref};
    pub use crate::keymap::{Action, KitAction, Shortcut};
    pub use crate::name::{AreaKey, ContainerKey, GroupKey, Id, IdKey, Message, NotificationKey, Part, PeerKey, PrefKey, StateKey};
    pub use crate::view::msg;
    pub use crate::strings::{KitMessage, Strings};
    pub use crate::model::{IntoModel, Model, controlled};
    pub use crate::graph::{Placement, viewport};
    pub use crate::events::{ClickEvent, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, WheelEvent};
    pub use crate::paint::{Bounds, Canvas};
    pub use crate::reactive::*;
    pub use crate::style::palette::tw;
    pub use crate::style::{AreaError, AreaRect, GapRule, GridAreas, Inherit, LayoutDefaults, LayoutEdit, Lookup, Shrink, Terminal, Dir, layout_defaults, set_layout_defaults, with_layout, ReadingOrder, RuleExtent, Color, Fill, FontWeight, Length, Rgba, StyleRefinement, Styled, StyledExt, TextAlign, conic_gradient, linear_gradient, px, radial_gradient, relative, rgb, rgba};
    pub use crate::style::{Align, Aligns, ContainerStyle, GridStyle, Grows, Insets, ItemOps, Margins, Orders, SequenceStyle, Spans};
    pub use craft_layout::Axis;
    pub use crate::motion::{Motion, Props};
    pub use craft_layout::{GridTemplate, LastLine, Track};
    pub use crate::theme::{Theme, ThemeEdit, colors, set_theme, theme, with_theme, with_theme_edits, toggle_dark};
    pub use crate::view::{Div, ElementRef, FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Prop, ScrollHandle, Text, View, button, canvas, column, dynamic, errored, for_each, grid, id_scope, loading, out_of_flow, overlay, portal, provide, repeat, row, scoped, sequence, show, switch, switch_on, text, virtual_list};
    pub use crate::view::arrange::{Grid, GridItem, Overlay, OverlayItem, Sequence, SequenceItem};
    pub use crate::view::switch::{Branches, SwitchItem, content};
}
