//! Upgrading: each breaking change since the last version, with the code
//! before and after. The examples compile (they are doc tests), so these
//! instructions cannot drift from the API (sheet row 92).
//!
//! ## A helper that takes a child takes `impl IntoView`
//!
//! `Element::child` and the components' slots take `impl IntoView<'b>`
//! (so a child of the wrong type gets an error naming it). A helper that
//! passed an `impl Into<View>` on to `child` changes its bound:
//!
//! ```
//! use craft_ui::rx::prelude::*;
//! // Before: fn card<'b>(body: impl Into<View<'b>>) -> Element<'b>
//! fn card<'b>(body: impl IntoView<'b>) -> Element<'b> {
//!     column().p_4().rounded_lg().child(body)
//! }
//! let _ = Harness::rx(200.0, 100.0, |_| card(label("Hello")).into());
//! ```
//!
//! An app's own type that was a child through `From<T> for View` also
//! implements `IntoView`:
//!
//! ```
//! use craft_ui::rx::prelude::*;
//! struct Badge(u32);
//! impl<'b> IntoView<'b> for Badge {
//!     fn into_view(self) -> View<'b> { label(&self.0.to_string()).into() }
//! }
//! let _ = Harness::rx(200.0, 100.0, |_| column().child(Badge(3)).into());
//! ```
//!
//! ## `Harness::text` fails on an id that is not there
//!
//! It returned `""`; it now panics naming the id. Where absence is
//! expected, ask with `try_text`:
//!
//! ```
//! use craft_ui::rx::prelude::*;
//! #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] enum Ids { Banner }
//! impl IdKey for Ids {}
//! let app = Harness::rx(200.0, 100.0, |_| column().into());
//! // Before: assert_eq!(app.text(Ids::Banner), "");
//! assert_eq!(app.try_text(Ids::Banner), None);
//! ```
//!
//! ## The desktop runner asks before closing
//!
//! A close request goes to `Ui::on_close_request` hooks; with none, the
//! window closes as before. An app that saved on exit itself can now ask:
//!
//! ```
//! use craft_ui::rx::prelude::*;
//! let _ = Harness::rx(200.0, 100.0, |cx| {
//!     let dirty = cx.input(false);
//!     cx.on_close_request(move |cx| !cx.ctx()[dirty]);
//!     column().into()
//! });
//! assert!(craft_ui::window::request_close());
//! ```
//!
//! ## New variants in open enums
//!
//! `PaintOp::Image`, `Role::Status` and `Role::MenuBar` were added. These
//! enums are `#[non_exhaustive]`: a `match` with a `_` arm needs nothing;
//! one over `craft_ui::exhaustive` views names them:
//!
//! ```
//! use craft_ui::a11y::Role;
//! fn describe(role: Role) -> &'static str {
//!     match role {
//!         Role::Status => "status",
//!         Role::MenuBar => "menu bar",
//!         _ => "other",
//!     }
//! }
//! assert_eq!(describe(Role::Status), "status");
//! ```
