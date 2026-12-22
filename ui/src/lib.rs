//! craft_ui: a GPUI-style UI framework with SolidJS 2.0 reactivity, styled
//! with GPUI's Tailwind-named builder methods and laid out by craft_flat.
//!
//! Elements are records over one element space (`craft_space`); their
//! styles and layout are stages of craft_scene, which lays them out with
//! craft_flat.
//! Text is shaped with HarfBuzz rules ([`text`]), and a frame is a [`paint::Scene`]
//! of quads, glyph runs, paths and clips. Interactive web apps use
//! `web/craft-canvas.js` and `craft_ui_gpu` to draw into one WebGPU canvas.
//! Headless tests can replay [`web`]'s command buffer with `web/craft-headless.js`.
//!
//! Frames repaint only what changed. Each element caches its paint
//! operations with device-pixel footprints, glyph by glyph; a frame diffs
//! the changed elements' operations and damages only what differs, leaving
//! out what an unchanged opaque fill covers and the interior a resized solid
//! fill keeps. Scrolling moves a container's cached content. Each damage
//! rectangle replays just the operations meeting it (`damage`, `Frame`).
//! Verus proves this equals a full repaint (`proofs/repaint.rs`), given
//! premises that `web::WebApp::check_frames` and `wasm-demo/headless/pixels.html`
//! check.
//!
//! The crate is `no_std` + `alloc`. The default `std` feature adds
//! thread-local runtimes (so tests run in parallel), stderr diagnostics and
//! SVG files from the harness; `font-inter` (default) bundles Inter. Build
//! this crate alone for Wasm with `--no-default-features --features font-inter
//! --target wasm32-unknown-unknown`. See `wasm-demo` for a WebGPU app.
//! The `compact` feature trades some speed for less
//! code (see craft_planes' `compact`).
//!
//! # Unsafe code
//!
//! Only the view kernel (`rx`: lifetime casts between scope contexts, and
//! the root's brand) and the no_std thread-local (`local`) use `unsafe`.
//! Everything else is checked by the compiler; the lint below keeps it so.

#![no_std]
#![recursion_limit = "256"]
#![deny(unsafe_code)]
#![warn(missing_docs)]

#[macro_use]
// Public for the macros (`cases!`, `#[open_enum]`), which run in other crates.
#[doc(hidden)]
pub extern crate alloc as __alloc;
extern crate alloc;
// The attribute macros (`#[messages]`, `#[open_enum]`, `#[name(..)]`) name
// this crate as `::craft_ui`, here too.
extern crate self as craft_ui;

/// craft_planes, for `#[derive(Model)]` in an app that names only
/// craft_ui.
#[doc(hidden)]
pub use craft_planes as __reactive;

/// Development patches and graph-directed invalidation.
pub use craft_planes::hot;

/// A public enum that can grow: `#[non_exhaustive]`, with exhaustive
/// views in a hidden module named after it (`Role` → `role_views`) and
/// `into_exhaustive` to match one. A fieldless one gets `ALL`, its values
/// in order.
///
/// ```
/// #[craft_ui::open_enum]
/// #[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// pub enum Size { Small, Large }
///
/// assert_eq!(Size::ALL, [Size::Small, Size::Large]);
/// match Size::Large.into_exhaustive() {
///     size_views::Owned::Small => {}
///     size_views::Owned::Large => {} // no `_ =>`: a new size is a compile error here
/// }
/// ```
pub use craft_macros::open_enum;

/// Make a function or method return a [`rx::View`] in its UI scope.
/// The final expression converts through [`rx::IntoView`]. This does
/// not create a scope, mount an element, or change when a view runs.
///
/// ```
/// use craft_ui::prelude::*;
/// #[view]
/// fn app(cx: &mut Ui) {
///     let name = cx.input(String::from("Ada"));
///     text_of(move |cx| &cx[name])
/// }
/// let _ = Harness::rx(320.0, 100.0, app);
/// ```
///
/// Write ordinary Rust lifetimes on state structs, impl blocks, and functions
/// that return a concrete builder. Use this attribute on functions and methods
/// with an omitted result type.
///
/// With an explicit `&mut Ui<'b>` or `&mut Sub<'b, 'p>` the result
/// lives for `'b`. Without a context the function's single lifetime
/// is used. On a method without a context, use `#[view('b)]` to
/// select the lifetime declared by its impl.
pub use craft_macros::view;
pub use craft_macros::{ModelDefault, computed, models};

/// Derive Clone and Copy when the actual fields implement those traits.
/// Useful for generic handles whose payload need not be Clone or Copy.
/// This derive leaves all lifetimes and field types as written.
///
/// ```
/// use craft_ui::prelude::*;
/// #[derive(ViewState)]
/// struct RowState<'b, T: 'static> { value: Input<'b, T> }
/// struct Payload;
/// fn require_copy<T: Copy>() {}
/// require_copy::<RowState<'static, Payload>>();
/// ```
///
/// Use ordinary derives for recursive state. Types with Drop cannot be Copy.
pub use craft_macros::ViewState;

pub use rx::Component;

/// A name enum: element ids, groups, peers, containers, preferences, areas
/// or keymap actions. `#[name(Id)]` (or `Group`, `Peer`, `State`, `Pref`,
/// `Container`, `Area`, `Action`) gives it `Clone, Copy, PartialEq, Eq,
/// Hash, Debug` and the impl its kind needs. Its values' fields must be
/// `Copy`; write the derives and impl by hand for one whose are not.
///
/// ```
/// use craft_ui::prelude::*;
///
/// /// Element ids.
/// #[name(Id)]
/// enum Ids { Save, Row(u32) }
///
/// #[name(Group)]
/// enum Card { Task }
///
/// #[name(Action)]
/// pub enum Act { NewTask, Save }
/// # let _ = (Ids::Save, Ids::Row(1), Card::Task, Act::NewTask, Act::Save);
/// ```
///
/// A kind not on that list does not compile:
///
/// ```compile_fail
/// #[craft_ui::name(Button)]
/// enum Ids { Save }
/// ```
pub use craft_macros::name;

/// A message enum: each variant is something the app says, its English in
/// `#[text("..")]`. It gets its exhaustive views (as [`open_enum`]), its
/// [`Message`](name::Message) impl with a stable key (`KitMessage::Page(3)`,
/// from variant names and arguments, not `Debug`) and its use as another
/// message's argument. The keys' namespace is the enum's name unless
/// `#[messages(namespace = "..")]` gives another.
///
/// A message can have other texts beside its value
/// ([`MessagePart`](strings::MessagePart)), after it:
/// `#[text("Save {0}", Tooltip = "Save {0} to disk", AccessKey = "S")] Save(String)`.
/// The value uses every argument (`format!` checks it); the other texts may
/// use any of them, as `{0}`, `{1}`.
///
/// ```
/// use craft_ui::prelude::*;
///
/// /// What the issue tracker says.
/// #[messages]
/// pub enum IssueMsg {
///     #[text("New issue")] NewIssue,
///     #[text("{0} issues")] Count(usize),
///     #[text("{0} has {1}")] Assigned(String, usize),
/// }
///
/// assert_eq!(IssueMsg::Count(3).english(), "3 issues");
/// assert_eq!(IssueMsg::Assigned("Ana".into(), 2).encode(), r#"IssueMsg::Assigned("Ana", 2)"#);
/// assert_eq!(IssueMsg::decode(r#"IssueMsg::Assigned("Ana", 2)"#), Some(IssueMsg::Assigned("Ana".into(), 2)));
/// ```
///
/// A struct variant names its arguments, and its templates name them too,
/// so a translation can move them and its translators read what each is:
///
/// ```
/// use craft_ui::prelude::*;
///
/// #[messages]
/// pub enum TaskMsg { #[text("Due on {date}")] Due { date: String } }
///
/// assert_eq!(TaskMsg::Due { date: "May 3".into() }.english(), "Due on May 3");
/// assert_eq!(TaskMsg::Due { date: "May 3".into() }.encode(), r#"TaskMsg::Due { date: "May 3" }"#);
/// ```
///
/// A template that names an argument its message does not have is a
/// compile error:
///
/// ```compile_fail
/// #[craft_ui::messages]
/// pub enum TaskMsg { #[text("Due on {day}")] Due { date: String } }
/// ```
///
/// Every message says its English; one without `#[text(..)]` does not
/// compile:
///
/// ```compile_fail
/// #[craft_ui::messages]
/// pub enum TaskMsg { #[text("Tasks")] Title, Due }
/// ```
///
/// Arguments are [`MessageArg`](strings::MessageArg)s: numbers, `String`,
/// `IconName`, and other messages' enums. The enum is `Clone`; one whose
/// arguments are all `Copy` may say `#[derive(Copy)]` too, and pass a
/// message on without cloning.
pub use craft_macros::messages;
#[cfg(feature = "std")]
extern crate std;

/// The `alloc` items std's prelude would provide.
#[allow(unused_imports)]
pub(crate) mod alloc_prelude {
    pub(crate) use alloc::borrow::ToOwned;
    pub(crate) use alloc::boxed::Box;
    pub(crate) use alloc::string::{String, ToString};
    pub(crate) use alloc::vec::Vec;
    // The builder traits of containers and items (`docs/history/LAYOUT.md` §2.3).
    pub(crate) use crate::style::{Aligns, ContainerStyle, GridStyle, Grows, Insets, ItemOps, Margins, Orders, SequenceStyle, Spans, Styled};
    // The kit writes Tailwind's names, with or without the feature.
    pub(crate) use crate::style::tailwind::{Tailwind, TailwindAligns, TailwindContainer, TailwindGrid, TailwindGrows, TailwindInsets, TailwindMargins, TailwindSequence, TailwindSpans};
    pub(crate) use crate::view::FluentBuilder;
}

#[macro_use]
#[allow(unsafe_code)]
mod local;
mod open_enum;

/// Exhaustive views of the kit's growable enums (see [`open_enum`]). Exempt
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
    pub use crate::components::button_variant_views::{Owned as ButtonVariant, Ref as ButtonVariantRef};
    pub use crate::components::alert_variant_views::{Owned as AlertVariant, Ref as AlertVariantRef};
    pub use crate::components::tab_variant_views::{Owned as TabVariant, Ref as TabVariantRef};
    pub use crate::components::group_box_variant_views::{Owned as GroupBoxVariant, Ref as GroupBoxVariantRef};
    pub use crate::components::description_layout_views::{Owned as DescriptionLayout, Ref as DescriptionLayoutRef};
    pub use crate::components::size_views::{Owned as Size, Ref as SizeRef};
    pub use crate::components::close_reason_views::{Owned as CloseReason, Ref as CloseReasonRef};
    pub use crate::components::edge_views::{Owned as Edge, Ref as EdgeRef};
    pub use crate::components::dialog_entrance_views::{Owned as DialogEntrance, Ref as DialogEntranceRef};
    pub use crate::components::toast_transition_status_views::{Owned as ToastTransitionStatus, Ref as ToastTransitionStatusRef};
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
mod blame;
pub mod input;
pub mod keymap;
pub mod looks;
pub mod recipe;
pub mod strings;
mod kit_german;
pub mod intl;
pub mod json;
pub mod remote;
pub mod script;
pub mod trace;
pub mod condition;
pub mod design;
pub mod inherit;
pub mod motion;
pub mod name;
pub mod platform;
pub mod url;
pub mod markdown;
pub mod highlight;
pub(crate) mod damage;
#[doc(hidden)]
pub mod memory;
mod hit;
mod extent;
mod invalidation;
mod zorder;
// Flat reference algorithms shared with the standalone Verus harness.
#[cfg(test)]
mod virtual_window;
#[cfg(test)]
mod prune;
mod tween;
mod animate;
mod plan;
/// Culling a renderer's draws (verified: `ui/proofs/repaint.rs`).
pub(crate) mod cull;
pub(crate) mod tiles;
pub(crate) mod layer_routing;
pub(crate) mod layer_change;
pub(crate) mod shape;
mod routing;
mod space;
mod walk;
mod wire;
mod math;
mod simd;


pub mod a11y;
pub mod app;
#[cfg(feature = "std")]
pub mod testing;
pub mod editing;
pub mod components;
mod graph;
#[doc(hidden)]
pub use graph::__element_census;
pub mod events;
pub mod focus;
pub(crate) mod paint;
mod held;
pub mod tasks;
pub mod style;
pub mod text;
pub mod theme;
pub mod view;
pub mod web;
pub mod window;
pub mod image;
pub mod upgrading;
pub(crate) mod soft;
mod pipeline;

pub use graph::{Placement, viewport};
pub mod render;
pub mod debug;
mod stages;
#[allow(unsafe_code)]
pub mod env;

#[doc(hidden)]
pub mod __private {
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::vec::Vec;
    pub use icu_locale_core;
    /// Whether two strings are the same, at compile time (`language_pack!`).
    pub const fn same_str(a: &str, b: &str) -> bool {
        let (a, b) = (a.as_bytes(), b.as_bytes());
        if a.len() != b.len() { return false; }
        let mut i = 0;
        while i < a.len() { if a[i] != b[i] { return false; } i += 1; }
        true
    }
}

/// The view API, on craft_planes (`docs/history/REACTIVE.md`). Its unsafe code is the
/// kernel's: lifetime casts between scope contexts, and the root's brand
/// (see the module docs).
#[allow(unsafe_code)]
pub mod rx;

// Select at the framework's feature boundary. A consuming application does
// not need to declare an identically named feature or resolve inactive code.
#[doc(hidden)]
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
#[macro_export]
macro_rules! __craft_auto_view {
    ({$($normal:tt)*} {$($patched:tt)*}) => { $($patched)* };
}

#[doc(hidden)]
#[cfg(not(all(feature = "auto-reload", debug_assertions, target_os = "linux")))]
#[macro_export]
macro_rules! __craft_auto_view {
    ({$($normal:tt)*} {$($patched:tt)*}) => { $($normal)* };
}

/// What an app uses: the view layer (`rx`), styles, names, events, the
/// theme, and the test harness. The one prelude: `use craft_ui::prelude::*`.
pub mod prelude {
    #[cfg(feature = "std")]
    pub use crate::testing::{TestApp, component_test, ui_test};
    pub use crate::app::{Harness, Target, animation_time, settle};
    pub use crate::a11y::{Role, Semantic, State};
    pub use crate::condition::{AnyContainer, Condition, ContainerQueries, Fact, Pref, pref, rule};
    pub use crate::keymap::{Action, KitAction, Shortcut};
    pub use crate::name::{Names, kind, Id, Message, Part};
    pub use crate::strings::{KitMessage, Locales, Strings};
    // The attributes that declare an app's enums.
    pub use crate::{messages, name, open_enum};
    pub use crate::ViewState;
    pub use crate::{ModelDefault, computed, models};
    pub use crate::graph::{Placement, viewport};
    pub use crate::events::{ClickEvent, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, WheelEvent};
    pub use crate::paint::{Bounds, Canvas};
    pub use crate::inherit::{Inherit, Lookup, Terminal};
    pub use crate::style::{AreaError, AreaRect, GapRule, GridAreas, LayoutDefaults, LayoutEdit, Shrink, Dir, layout_defaults, ReadingOrder, RuleExtent, Color, Fill, FontWeight, Length, Rgba, StyleRefinement, Styled, TextAlign, conic_gradient, linear_gradient, px, radial_gradient, relative, rgb, tw};
    pub use crate::style::{Align, Aligns, ContainerStyle, GridStyle, Grows, Insets, ItemOps, Margins, Orders, SequenceStyle, Spans};
    pub use crate::style::{Axes, BorderStyle, Corners, Cursor, FontStyle, Px, Radius, Relative, Sides, TextOverflow, Visibility, WhiteSpace, space};
    #[cfg(feature = "tailwind")]
    pub use crate::style::tailwind::{Tailwind, TailwindAligns, TailwindContainer, TailwindGrid, TailwindGrows, TailwindInsets, TailwindMargins, TailwindSequence, TailwindSpans};
    pub use craft_flat::declare::{Axis, GridTemplate, LastLine, Lu, Track};
    pub use crate::motion::{Motion, Props};
    pub use crate::theme::{ColorToken, Theme, ThemeEdit, colors, theme};
    pub use crate::view::{AnyItem, ElementRef, FluentBuilder, Grid, GridItem, Overlay, OverlayItem, Sequence, SequenceItem};
    pub use crate::rx::{Model, ModelHandle};
    pub use crate::rx::components::{ReadBinding, WriteBinding};
    pub use crate::rx::{ActionHandle, Cancellation, Live, Mutation, ResourcePolicy, TaskHandle, staged, try_staged};
    pub use crate::rx::{Chain, Children, Ctx, Derived, Element, EntryRow, Template, HostCell, Input, IntoView, Keyed, Row, Selection, Slice, Groups, Group, ItemText, Query, rows, Sub, SwitchItem, Ui, View, column, div, for_each, for_each_in, grid, id_scope, label, lens, portal, Presence, row, show, spacer, span, Span, switch, text, text_of, view};
    pub use crate::rx::components::{Collection, Navigable, Searchable, Selectable};
    pub use crate::rx::components::{Binding, Bound, Changes, Control, Described, Disable, IntoBinding, Labeled, ReportsChanges, SelectionControl, Sizes, ValueView};
    pub use crate::rx::components::{HasLeading, HasTrailing, Decorated, HasParts, SplitParts};
    pub use crate::rx::access::{access, permission, Decision, Decisions, Permission};
    pub use crate::rx::{Accessible, Capabilities, CapabilityTarget, Focusable, FocusHandle, Interactive, InteractiveControl, Pressable, Scrollable, ScrollableView, ScrollControl, ScrollHandle};
    pub use crate::rx::{At, Text, Component, ScopedViewBuilder, ViewBuilder, action, dynamic, dynamic_element, live_view};
    pub use crate::rx::{AppEvent, Click, Dismiss, Drag, DragCancel, DragPreview, Dropped, Submit, Focus, FocusWithin, Hover, KeyDown, MouseDown, MouseMove, MouseUp, On, Typed, Wheel, listen};
    pub use crate::env;
    pub use crate::rx::look;
}
