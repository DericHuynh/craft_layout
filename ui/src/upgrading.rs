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
//! #[messages] enum Msg { #[text("Save")] Save }
//! let name = String::from("Ada");
//! // Before: Button::new("Save"), label(&name)
//! let _ = Harness::rx(200.0, 100.0, move |_| column()
//!     .child(craft_ui::rx::components::Button::new(Msg::Save))
//!     .child(label(Text::data(name.clone())))
//!     .into());
//! ```
//!
//! `Text::untranslated("..")` is for tests, examples and prototypes (it
//! was `Text::fixed`, deprecated so each use warned; the name now says it,
//! and no `#![allow(deprecated)]` is needed). Components keep the `Text`, so a message label is found by
//! its key and a button takes its tooltip from its message: the `.message`
//! builders are gone (`Button::message(m)` is `Button::new(m)`,
//! `Tag::message(m)` is `Tag::new(m)`, `.message(m)` on a toggle, checkbox
//! or switch is `.label(m)`, `message_tab` is `tab`), and `Caption` is
//! `Text` (`Caption::message(m)` is `m`). A button with no words yet is
//! `Button::blank()`, an icon button `Button::icon_only(icon, message)`.
//! `Harness::untranslated_texts()` lists the `Text::untranslated` words
//! on screen: an app's identity test asserts it is empty.
//!
//! ## One text: `label` for words, `text` for a rule
//!
//! `msg`, `msg_part`, `msg_styled`, `msg_text`, `text_spans` and
//! `aria_label_message` are gone, and a `text` rule returns `Text`, not a
//! `String`:
//!
//! | Before | After |
//! |---|---|
//! | `msg(M::Save)` | `label(M::Save)` |
//! | `msg_part(m, part)` | `Text::part(m, part).map(label)` |
//! | `msg_styled(m, [(0, span("").text_color(c))])` | `label(Text::from(m).style_arg(0, \|s\| s.text_color(c)))` |
//! | `text_spans([span("a"), span("b").font_bold()])` | `label([span(M::A), span(M::B).font_bold()])` |
//! | `text(move \|cx\| t(M::Count(cx[n])))` | `text(move \|cx\| M::Count(cx[n]))` |
//! | `text(move \|cx\| cx[note].title.clone())` | `text(move \|cx\| Text::data(cx[note].title.clone()))` |
//! | `.aria_label_message(m)` | `.aria_label(m)` |
//! | `.label_with(\|cx\| String)`, `.aria_value_text(\|cx\| String)` | the rule returns `impl Into<Text>` |
//! | `AlertDialog::cancel_text(Some("No"))`, `cancel_text(None)` | `.cancel_text(M::No)`, `.no_cancel()` |
//! | `Notification::new("Saved")` | `Notification::new(M::Saved)` |
//! | `impl IconKey { fn label(&self) -> TextSource }` | `fn label(&self) -> Text` |
//!
//! `span` takes `impl Into<Text>`, so a run is a message, data or fixed
//! like any text. A `text` rule runs again under the strings and theme it
//! was built in, and its element follows the message key as it changes.
//! `strings::text(&m)` still gives a message's words as a `String`, for
//! what is not shown in an element (a window title, the clipboard, an
//! app's seeded data).
//!
//! ```
//! use craft_ui::prelude::*;
//! #[messages] enum Msg { #[text("{0} items")] Count(u32), #[text("{0} joined")] Joined(String) }
//! let _ = Harness::rx(300.0, 100.0, |cx| {
//!     let n = cx.input(3u32);
//!     column()
//!         .child(text(move |cx| Msg::Count(cx[n])))
//!         .child(label(Text::from(Msg::Joined(String::from("Ana"))).style_arg(0, |name| name.font_bold())))
//!         .into()
//! });
//! ```
//!
//! ## Element styles under conditions are `.when(condition, ..)`
//!
//! | Before | After |
//! |---|---|
//! | `.hover(f)`, `.focus(f)`, `.active(f)` | `.when(State::Hover, f)`, `.when(State::Focus, f)`, `.when(State::Pressed, f)` |
//! | `.when_state(c, f)`, `.when_container(q, f)` | `.when(c, f)`, `.when(q, f)` |
//! | `.group_hover(g, f)` (`_focus_within`, `_active`) | `.when(State::group(g, State::Hover), f)` |
//! | `.when_pref(key, f)` | `.when(env::Pref(key), f)` |
//! | `.when(flag, \|e\| e.child(..))` on an element | an `if`: an element's `.when` takes a condition and a style |
//!
//! Conditions combine: `.when(State::Hover & env::Pref(Pref::Dark), f)`,
//! `!State::Disabled`, `a | b`. `.when(rule(move |cx| cx[selected] == id), f)`
//! is a condition over cells (it runs as the element's own rule), and
//! `.when(true, f)` applies `f` while the element is built. `State::Hover`
//! and `State::Pressed` hold only while the element is enabled, as
//! `.hover` and `.active` did.
//!
//! ## Hosts take `Input` through `send`
//!
//! `Harness::apply(&input)` and `try_apply(&input)` are `Host::send(input)`,
//! which returns an error naming a target that matches nothing (the
//! friendly methods, `click` and the rest, still panic at the caller's line
//! for a test). `Input` now also says what a device sends: `PointerMove`,
//! `PointerDown`, `PointerUp`, `Wheel`, `Touch`, `Compose`, `Commit`,
//! `Paste`, `DropFiles`, each with a text form (`down:12,30:left`). The web
//! host is a `Host` too, so a session recorded with `Recorder` replays in
//! either with `input::replay(&mut host, &lines)`.
//!
//! ```
//! use craft_ui::input::{Host, Input, replay};
//! use craft_ui::prelude::*;
//! let mut app = Harness::rx(200.0, 100.0, |_| column().into());
//! // Before: app.apply(&Input::parse("wait:16").unwrap());
//! app.send(Input::parse("wait:16").unwrap()).unwrap();
//! replay(&mut app, &["move:10,10", "wait:16"]).unwrap();
//! ```
//!
//! ## One context: no `.ctx()` or `.cx()`
//!
//! `Ui` is its scope's context (it derefs to `Scoped`, which derefs to the
//! root's `Ctx`), so reads, writes and the engine's operations go through
//! it directly, and a `&mut Ui` is a `&Ctx` or a `&mut Ctx` where one is
//! asked for:
//!
//! | Before | After |
//! |---|---|
//! | `row.cx.ctx()[row.item]` | `row.cx[row.item]` |
//! | `cx.ctx().insert(notes, id, note)` | `cx.insert(notes, id, note)` |
//! | `toasts.push(cx.ctx(), n)`, `list.reload(cx.ctx())` | `toasts.push(cx, n)`, `list.reload(cx)` |
//! | `env::get(cx.ctx(), Key)`, `f(cx.cx())` | `env::get(cx, Key)`, `f(cx)` |
//! | `cx.ctx().keyed()` (made at the root) | `cx.keyed()` is the scope's; `cx.root().keyed()` when it must outlive the scope |
//!
//! A creator called through a scope is the scope's own (`fold`, `project`
//! and `recursive_family` joined the others), so nothing made in a
//! component outlives it by accident.
//!
//! ## Placement is `.place(At)`
//!
//! An element says where it goes; the parent no longer places a child.
//!
//! | Before | After |
//! |---|---|
//! | `parent.overlay(child, \|at\| ..)` | `parent.child(child.place(At::overlay(\|at\| ..)))` |
//! | `out_of_flow(el, \|at\| ..)` | `el.place(At::overlay(\|at\| ..))` |
//! | `.placed_with(\|cx, at\| ..)` | `.place(At::overlay_with(\|cx, at\| ..))` |
//! | `.anchored(trigger, placement, 4.0)` | `.place(At::anchored(trigger, placement).gap(px(4.0)))` |
//! | `.anchored_at(point, placement)` | `.place(At::at_point(point, placement))` |
//! | `.centered()` on an element | `.place(At::window_center())` |
//!
//! ## Element events are `.on(event, ..)`
//!
//! An element hears every event through one method; the event says what
//! its handler gets, so the closure needs no annotations. A component's
//! own callbacks (`Button::on_click`, `Select`'s choice) are unchanged.
//!
//! | Before | After |
//! |---|---|
//! | `.on_click(\|cx\| ..)` | `.on(Click, \|cx, _\| ..)` |
//! | `.on_click_event(\|cx, e\| ..)` | `.on(Click, \|cx, e\| ..)` |
//! | `.on_mouse_down(button, f)`, `.on_mouse_up(button, f)` | `.on(MouseDown(button), f)`, `.on(MouseUp(button), f)` |
//! | `.on_mouse_move(f)`, `.on_scroll_wheel(f)`, `.on_key_down(f)` | `.on(MouseMove, f)`, `.on(Wheel, f)`, `.on(KeyDown, f)` |
//! | `.on_drag(f)`, `.on_drop(f)`, `.on_text(f)` | `.on(Drag, f)`, `.on(Dropped, f)`, `.on(Typed, f)` |
//! | `.on_hover(\|cx, over\| ..)`, `.on_focus(..)`, `.on_focus_within(..)` | `.on(Hover, \|cx, &over\| ..)`, `Focus`, `FocusWithin` |
//! | `.on_action(EditAction::Copy, \|cx\| ..)` | `.on(EditAction::Copy, \|cx, _\| ..)` |
//! | `.on_dismiss(\|cx\| ..)` | `.on(Dismiss, \|cx, _\| ..)` |
//! | `events::Drag` | `events::DragEvent` |
//!
//! New: app events. `impl AppEvent for RemoveRow {}`, `cx.emit(RemoveRow(id))`
//! in a handler, `.on(listen::<RemoveRow>(), |cx, e| ..)` on an element
//! around it; the nearest listener hears it (every one when
//! `const BUBBLES: bool = true`), and from a portal it goes on through the
//! element that opened the portal.
//!
//! ## Styles: the core by default, Tailwind's names behind a feature
//!
//! The default style API is the core: one setter per property, with the
//! sides, corners or axes it applies to and a value its property can take
//! (`padding(Sides::X, space(3.0))`, `radius(Corners::TOP, Radius::Theme)`,
//! `size(Axes::X, relative(0.5))`, `border(Sides::BOTTOM, px(1.0))`).
//! Tailwind's names (`p_4`, `rounded_lg`, `items_center`) are the
//! `tailwind` feature's traits (`Tailwind`, `TailwindContainer`, ..., in
//! the prelude with the feature). `px` and `relative` return `Px` and
//! `Relative`, which convert to `Length` where a property takes any
//! length; a padding, border, gap or radius takes `Px`, so a fraction
//! there is a compile error instead of nothing.
//!
//! | Before | After |
//! |---|---|
//! | `.p_4()`, `.rounded_lg()` (no feature) | `craft_ui = { features = ["tailwind"] }`, or `.padding(Sides::ALL, space(4.0))`, `.radius(Corners::ALL, px(8.0))` |
//! | `.border_color(c)` | `.border_color(Sides::ALL, c)` |
//! | `.size(l)`, `.min_size(l)`, `.max_size(l)` | `.size(Axes::BOTH, l)`, ... |
//! | `.gap(l)` | `.gap(Axes::BOTH, l)` |
//! | `.border(l)`, `.outline_width(w)` | `.border(Sides::ALL, l)`, `.outline_width(Sides::ALL, w)` |
//! | `.inset(l)` on an item | `.inset(Sides::ALL, l)` |
//! | `.p(relative(..))` (did nothing) | does not compile |
//! | `StyledExt` | gone: its names are `Tailwind`'s, its outline setters `Styled`'s |
//!
//! ## `label` and `description` are traits
//!
//! Components share `.label(..)` through `Labeled` and `.description(..)`
//! through `Described`, as `.id` and `.disabled` through `Control` and
//! `Disable`; all four are in the prelude. Code that does not use the
//! prelude imports them (`use craft_ui::rx::components::Labeled;`). An
//! app's component gets them by keeping an `Option<Text>` and
//! implementing the trait's slot method.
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
//! out (`Row::presence`). A collection or a selection is windowed with
//! `for_each_in(shown).virtualized(est).row(cx, row)` (or `.template(cx,
//! build)`): it follows the keys that changed, so an entry coming, going or
//! moving costs the same in a list of a hundred rows or a million.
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
//! let _ = Harness::rx(200.0, 100.0, |cx| {
//!     let picked = cx.input(None::<u32>);
//!     column().child(show(move |cx| cx[picked]).then(|Row { cx, item, .. }| {
//!         text(move |cx| Text::data(format!("#{}", cx[item]))).into()
//!     }).otherwise(|_| label(Text::untranslated("Nothing picked")).into())).into()
//! });
//! ```
//!
//! ## Settings are environment keys
//!
//! The window's settings and a subtree's are one mechanism, `env`, with a
//! key per setting (`env::Theme`, `Locale`, `Region`, `Layout`,
//! `ReducedMotion`, `Pref(K)`, `Icons`, `Messages::<M>::KEY`) and an app's
//! own keys the same way (`impl EnvKey`):
//!
//! | Before | After |
//! |---|---|
//! | `set_theme(t)` | `env::set(env::Theme, t.into())` |
//! | `toggle_dark()`, `set_dark(on)` | `env::set(env::Theme, Theme::dark().into())` (or `light`) |
//! | `set_locale(l)`, `set_region(r)`, `set_layout_defaults(d)`, `set_reduced_motion(b)` | `env::set(env::Locale, l)`, `env::set(env::Region, r)`, `env::set(env::Layout, d)`, `env::set(env::ReducedMotion, b)` |
//! | `set_pref(K, on)` | `env::set(env::Pref(K), on)` |
//! | `choose_pref(K::A)` | `env::set(env::Pref(K::A), true)` and the others `false` |
//! | `with_theme(Theme::dark, c)` | `env::provide(env::Theme, Theme::dark().into(), c)` |
//! | `with_region(r, c)`, `with_layout(d, c)` | `env::provide(env::Region, r, c)`, `env::provide(env::Layout, d, c)` |
//! | `with_theme_edits(edit, c)` | `env::refine(env::Theme, edit, c)` |
//! | `with_theme_edits(Inherit::…, c)` | `env::refine_from(env::Theme, Inherit::…, ThemeEdit::new(), c)` |
//! | `with_icons(set, c)`, `with_icons_as(base, set, c)` | `env::refine(env::Icons, set, c)`, `env::refine_from(env::Icons, base, set, c)` |
//! | `with_strings::<M>(s, c)`, `with_strings_as::<M>(base, s, c)` | `env::refine(env::Messages::<M>::KEY, s, c)`, `env::refine_from(..)` |
//! | `provide(value, view)`, `context::<T>()` | a key: `env::provide(Key, value, c)`, `env::get(cx, Key)` |
//!
//! `ThemeEdit::inherit` and `ThemeEdit::from(Inherit)` are `refine_from`'s
//! base.
//!
//! A component's look is a key too: `with_recipe::<looks::Button>(Brand, c)`
//! is `env::refine(env::Looks::<looks::Button>::KEY, Brand, c)`,
//! `with_recipe_as` is `env::refine_from`, and a closure
//! `|options: &ButtonOptions, look: Look| ..` is a recipe. `env::set` on
//! `Icons`, `Messages::<M>::KEY` and `Looks::<C>::KEY` sets the window's,
//! which every subtree starts from.
//!
//! ```
//! use craft_ui::prelude::*;
//! /// Which API the app talks to.
//! struct Server;
//! impl env::EnvKey for Server { type Value = &'static str; fn default() -> &'static str { "prod" } }
//! let app = Harness::rx(300.0, 100.0, |_| env::provide(Server, "staging", |_| {
//!     text(|cx| Text::data(env::get(cx, Server)))
//! }));
//! assert_eq!(app.texts(), ["staging"]);
//! env::set(env::Theme, Theme::dark().into());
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
//! let _ = Harness::rx(200.0, 100.0, |_| card(label(Text::untranslated("Hello"))).into());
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
//! ## Every view takes the style helpers; `Element::item` is gone
//!
//! A component, a list, a branch or a portal takes `.flex_1()`, `.w(..)`
//! and the rest as an element does: the style goes to the elements it puts
//! in its parent (a list's to each row). Every kit component takes them.
//! `.item(child, |it| ..)` was the same as styling the child, which is the
//! one way now:
//!
//! ```
//! use craft_ui::prelude::*;
//! // Before: row().item(label(Text::untranslated("Search")), |it| it.flex_1())
//! let _ = Harness::rx(300.0, 100.0, |_| row().child(label(Text::untranslated("Search")).flex_1()).into());
//! // A list's rows, each as wide as the row leaves them:
//! let _ = Harness::rx(300.0, 100.0, |_| row().child(for_each(|_| 0..3).row(|_| label(Text::untranslated("cell")).into()).flex_1()).into());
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
//!     cx.on_close_request(move |cx| !cx[dirty]);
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
