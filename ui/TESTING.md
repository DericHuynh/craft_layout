# Testing Craft components

With the `std` feature, `craft_ui::prelude::*` includes `TestApp`, `#[ui_test]` and `#[component_test]`. The existing `Harness` and `WebApp` APIs remain available. Every generated case runs in a fresh headless window. The frame checker compares incremental rendering with a fresh full paint from the first frame onward.

## Run an interaction matrix

Put the test attribute above the matrix options. The macro emits one independent libtest function per combination. A failing test's name includes the viewport, appearance and locale, so it can be rerun by name. The defaults are desktop, light and English. Locales can be simple identifiers or quoted language tags.

```rust
use craft_ui::{prelude::*, rx::components::Button};

#[ui_test]
#[devices(phone, tablet, desktop)]
#[themes(light, dark)]
#[locales(en, "es-MX", ar, ja)]
fn close_button(app: &mut TestApp) {
    app.mount(|_| Button::new(KitMessage::Close).into());
    app.button(KitMessage::Close).focus().expect_focused();
    app.expect_accessible();
    app.expect_no_text_overlap();
    app.expect_no_overflow();
}
```

The host supplies the initial palette, language, number formatting and direction. Applications can override the palette, and must provide their own message translations. Use a typed message like `KitMessage::Close` to keep queries independent of translated spelling. A `&str` finds a control by its exact name, for names that are data: `app.button("Dee")`.

Check visible text with `app.expect_message(Msg::Total(22))` and use
`app.expect_no_message(Msg::Total(12))` to check that an old total disappeared.
These assertions match the message and all its arguments across translations.
They use `Harness::message_inks`, which excludes fully clipped text. Literal
text with the same spelling and accessible names alone do not count.
When a message is laid out but scrolled away, clipped or hidden, the failure
says which. Call `app.scroll_to_message(Msg::Total(22))` to scroll to it as a
person would.
Use `app.get(Ids::Total).expect_text("Total $22")` to check the actual
wording. The [print quote example](examples/first_use_app.rs) checks both.

`expect_accessible` runs the existing tree and text contrast audit. `expect_no_text_overlap` compares visible text inks. `expect_no_overflow` checks visible boxes against the window and allows private contents inside scroll and clip boundaries. `expect_no_sideways_overflow` finds what that allows: text or a control cut off at the side edge of an area that scrolls or clips it, such as a table's last column on a phone. Leave it out where scrolling sideways is meant.

A click presses and releases at one point. If the press itself moves the target away, for example because it closed something above, the release would land elsewhere. The click then fails with how far the target moved and what was under the pointer instead. What acts on the press alone, such as an element that only takes focus, can move freely.

Use `app.advance(300.)` for timers and animation. Call `app.harness()` or `app.web()` for lower-level operations. The generated test flushes its final frame. Call `app.expect_valid_frames()` after intermediate harness actions when the distinction between successive frames matters.

## Reuse interaction checks

A fixture can take no arguments or accept the mounting `Ui`. Return a view or any component implementing `IntoView`. Include at least one matching control for each requested contract. Craft remounts the fixture before each check.

```rust
use craft_ui::{prelude::*, rx::components::*};

#[component_test(Sidebar)]
#[contracts(Focusable, Scrollable, Selectable, Resizable)]
fn navigation<'b>(cx: &mut Ui<'b>) -> impl IntoView<'b> {
    row().size(Axes::BOTH, relative(1.0)).child(
        Sidebar::new()
            .selection(cx.input(0usize))
            .resizable(256.)
            .child(SidebarItem::new(Text::data("Inbox")).value(0))
            .child(SidebarItem::new(Text::data("Sent")).value(1))
    )
}
```

| Contract | Check |
|---|---|
| `Focusable` | Tab reaches an enabled control with visible focus |
| `Pressable` | A clickable control shows press feedback until release |
| `Disabled` | Clicking a disabled control preserves its state and focus |
| `Scrollable` | A scroll viewport exists, clamps at the end and returns to the beginning |
| `Selectable` | Enter selects a focusable, previously unselected item |
| `Resizable` | A named, oriented splitter exposes a valid range and responds to Home and End |
| `Submittable` | A form holds back an empty submit, saves on one click once corrected, and leaves no errors |
| `Accessible` | Craft's tree and contrast audits have no findings |

These checks exercise a representative control in each isolated fixture. Use explicit tests for multi-selection, pointer gestures, disabled-state behavior or item-specific outcomes. Combine the matrix options with `#[component_test]` to check the same contracts in multiple locales.

`Submittable` fills required fields that accept any value. When a field needs a particular one, name the button and correct the form yourself. Leave focus in the last field, as a person does:

```rust
app.expect_submits(Msg::Save, |app| {
    app.text_input(Msg::Email).type_text("ana@example.com");
});
```

## Trace an update

The real gallery test in [shell_contracts.rs](gallery/tests/shell_contracts.rs) drives both physical sidebar edges with the same command.

```rust
use craft_ui::prelude::*;
use craft_ui_gallery::{ShellMsg, app as gallery};

#[ui_test]
#[locales(en, ar)]
fn resize(app: &mut TestApp) {
    app.mount(gallery);
    app.watch("width", |h| h.bounds(Role::Navigation.named(ShellMsg::Navigation)).width);
    let trace = app.trace_updates(|app| {
        app.sidebar_named(ShellMsg::Navigation)
            .resize_to(288)
            .expect_width(288);
    });
    assert_eq!(trace.changed.len(), 1, "{trace:?}");
}
```

Watches compare a read-only observation's debug representation before and after an interaction. `mounted` and `unmounted` count attached element identities, including hidden elements. Replacing a subtree with one of equal size is observable. Elements created and removed within the interval are excluded. The `work` field reports the differences in layout evaluations, painted elements and reused segments. Avoid resetting the counters inside the interaction.

With `--features inspector`, `trace.recomputed` also lists the property, evaluation count and direct reactive source identifiers of each binding that ran and remains mounted. It is empty without the feature. A watch that stayed equal may still have been recomputed. Keep tracing separate from performance measurements because snapshots allocate.

## Write a gallery case

Use [the story helpers](gallery/src/testing.rs) for examples in the gallery.
`play` mounts the story inside the responsive gallery shell, then runs the
same steps on desktop and phone. Name the action and check its observable
result. For example, the [Card story](gallery/tests/cases/layout.rs) drives
a real footer button.

```rust
use craft_ui_gallery::testing::*;

#[test]
fn upgrade_from_the_card() {
    play(Story::Card, vec![
        see("Show the current plan").check(C::shows("Pro plan")),
        s("click:Upgrade", "Upgrade the plan").check(C::shows("You're on Pro.")),
    ]);
}
```

For an appearance change, check the paint, bounds or visible content on the
stage as well as any generated code. Use `play_sized` when navigation differs
by viewport. If a configuration needs a custom view, `fixture_page` gives it
the same heading, theme and stage.

A component test imported from `ui/tests` keeps its own window and theme.
This preserves pixel assertions, focus order and target coordinates. The
gallery displays the recording inside a labeled preview with its original
dimensions. Checks on pure values can have no frame. Protected content stays
out of recordings.

From `ui/gallery`, run `cargo test --test cases` for the original stories,
`cargo test --test component_tests` for the embedded suite and
`cargo test --test stories --test themes` to test the player and theme scopes.
Use `node loading_check.mjs` for the pre-WASM theme and locale checks and
`node renderer_check.mjs` for simulated surface failures. Both use Playwright.
After `sh build.sh && sh artifact.sh`, run `node loading_check.mjs --gpu` to
boot both pages with the built WASM in Chromium using SwiftShader. The check
follows a live OS theme change and restores the saved choice on reload.
Set `CHROMIUM_PATH` to use an installed Chromium executable.
