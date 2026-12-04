//! Upgrading: each breaking change since the last version, with the code
//! before and after. The examples compile (they are doc tests), so these
//! instructions cannot drift from the API (sheet row 92).
//!
//! ## Words are `Text`, not `&str`
//!
//! Every builder that shows words (`Button::new`, `.label`, `.title`,
//! `.description`, `.placeholder`, `.tooltip`, `label(..)`; a `.child` is
//! `label(M::Save)` or `Text::data(..)`)
//! takes `impl Into<Text>`. A message converts by itself; the user's words
//! say so; English written in place says so and warns:
//!
//! ```
//! use craft_ui::prelude::*;
//! craft_ui::messages! { enum Msg in msg_views { Save => "Save" } }
//! let name = String::from("Ada");
//! // Before: Button::new("Save"), label(&name)
//! let _ = Harness::rx(200.0, 100.0, move |_| column()
//!     .child(craft_ui::rx::components::Button::new(Msg::Save))
//!     .child(label(Text::data(name.clone())))
//!     .into());
//! ```
//!
//! `Text::fixed("..")` is for tests, examples and prototypes: it is
//! deprecated, so each use warns until allowed (`#![allow(deprecated)]` in
//! a test file). Components keep the `Text`, so a message label is found by
//! its key and a button takes its tooltip from its message: the `.message`
//! builders are gone (`Button::message(m)` is `Button::new(m)`,
//! `Tag::message(m)` is `Tag::new(m)`, `.message(m)` on a toggle, checkbox
//! or switch is `.label(m)`, `message_tab` is `tab`), and `Caption` is
//! `Text` (`Caption::message(m)` is `m`). A button with no words yet is
//! `Button::blank()`, an icon button `Button::icon_only(icon, message)`.
//! `Harness::fixed_texts()` lists the `Text::fixed` words on screen: an
//! app's identity test asserts it is empty.
//!
//! ## Lists are `for_each`
//!
//! `each`, `keyed`, `repeat`, `each_of`, `Element::each`, `virtual_list`
//! and `virtual_list_by` are one builder, with what they did as options:
//!
//! | Before | After |
//! |---|---|
//! | `each(items, key, row)`, `.each(items, key, row)` | `for_each(items).key(key).row(row)` |
//! | `keyed(pairs, row)` | `for_each(pairs).pairs().row(row)` |
//! | `repeat(count, row)` | `for_each(move \|cx\| 0..count(cx)).row(..)`, the index in `row.item` |
//! | `each_of(shown, row)` | `for_each_in(shown).row(row)` |
//! | `virtual_list_by(cx, keys, est, row)` | `for_each(keys).key(\|k\| *k).virtualized(cx, est, row)` |
//! | `virtual_list(cx, count, est, row)` | `for_each(move \|cx\| 0..count(cx)).virtualized(cx, est, row)` |
//!
//! New: `.empty(view)`, and `.presence(motion)` for rows that ease in and
//! out (`Row::presence`).
//!
//! ## Branches are `show(..).then(..)`
//!
//! `show`, `show_or`, `when`, `presence` and `errored` are one builder.
//! `show` takes a rule giving a `bool`, an `Option` (the payload is the
//! row's item) or a `Result` (`then` gets the value, `otherwise` the
//! error); each branch is a row function, as in `for_each`:
//!
//! | Before | After |
//! |---|---|
//! | `show(cond, \|cx\| ..)` | `show(cond).then(\|Row { cx, .. }\| ..)` |
//! | `show_or(cond, a, b)` | `show(cond).then(a).otherwise(b)` |
//! | `when(f, row)` | `show(f).then(row)` |
//! | `errored(f, ok, failed)` | `show(f).then(ok).otherwise(failed)` |
//! | `presence(cond, motion, \|cx, p\| ..)` | `show(cond).presence(motion).then(\|Row { cx, presence: p, .. }\| ..)` |
//!
//! `show(..)` is a view by `.into()` where a `View` is expected (it is
//! already one for `.child`). `Row::presence` is always there: a row of a
//! region without `.presence(motion)` is always in.
//!
//! ```
//! use craft_ui::prelude::*;
//! # #[allow(deprecated)]
//! let _ = Harness::rx(200.0, 100.0, |cx| {
//!     let picked = cx.input(None::<u32>);
//!     column().child(show(move |cx| cx[picked]).then(|Row { cx, item, .. }| {
//!         text(move |cx| format!("#{}", cx[item])).into()
//!     }).otherwise(|_| label(Text::fixed("Nothing picked")).into())).into()
//! });
//! ```
//!
//! ## A helper that takes a child takes `impl IntoView`
//!
//! `Element::child` and the components' slots take `impl IntoView<'b>`
//! (so a child of the wrong type gets an error naming it). A helper that
//! passed an `impl Into<View>` on to `child` changes its bound:
//!
//! ```
//! use craft_ui::prelude::*;
//! // Before: fn card<'b>(body: impl Into<View<'b>>) -> Element<'b>
//! fn card<'b>(body: impl IntoView<'b>) -> Element<'b> {
//!     column().p_4().rounded_lg().child(body)
//! }
//! # #[allow(deprecated)]
//! let _ = Harness::rx(200.0, 100.0, |_| card(label(Text::fixed("Hello"))).into());
//! ```
//!
//! An app's own type that was a child through `From<T> for View` also
//! implements `IntoView`:
//!
//! ```
//! use craft_ui::prelude::*;
//! struct Badge(u32);
//! impl<'b> IntoView<'b> for Badge {
//!     fn into_view(self) -> View<'b> { label(Text::data(self.0.to_string())).into() }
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
//! use craft_ui::prelude::*;
//! #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] enum Ids { Banner }
//! impl Names<kind::Id> for Ids {}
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
//! use craft_ui::prelude::*;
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
