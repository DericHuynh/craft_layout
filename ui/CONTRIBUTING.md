# Contributing to craft_ui

How to build the crate, run its suites, add a test and read a failing
frame. `ARCHITECTURE.md` describes the engine. Read it first if you are
changing anything below the widgets.

## Building

The workspace builds on stable Rust 1.100.1, pinned in
`rust-toolchain.toml` at the repository root (rustup picks it up), with
the `wasm32-unknown-unknown` target for the web:

```sh
cd ui
cargo check --features std           # the native build
cargo check --no-default-features    # no_std + alloc
```

`reactive/` pins its own nightly for its Polonius tests; craft_planes
itself builds on stable as craft_ui's dependency.

The crates are `no_std` with `alloc`. Code that needs `std` (environment
variables, files, the frame checker) goes under `#[cfg(feature = "std")]`,
so check both builds before sending a change.

Turn debug info and incremental builds off for the suites. They are large,
and those settings keep the target directory small:

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
```

The gallery (`gallery/`) is the storybook and the end-to-end test bed.
Build it with `gallery/build.sh` and serve `gallery/www/` over HTTPS or
localhost in a WebGPU browser. `gallery/artifact.sh` packages the page and
JavaScript together. Serve the generated Wasm file alongside the page.

Automated Canvas 2D tests import `web/craft-headless.js` separately. Run
`node gallery/composite_check.mjs` after the gallery build to check layer
replay. For the demo fixtures, run `wasm-demo/build.sh headless` and
serve `wasm-demo/headless/` to run `pixels.html`, `replay.html` or
`test.html`. See [Compositing](COMPOSITOR.md) for the renderer contracts.

## Choosing UI text

- Use `#[messages]` for app and kit copy, including placeholders, accessibility
  labels and announcements. Pass messages directly to controls, children and
  typed access branches, e.g. `Button::new(Msg::Publish)` and
  `.denied(|| Msg::AccessDenied)`. Use `label(Msg::Title)` for element styling.
- Use `Text::data(value)` for verbatim content such as a filename, a person's
  name or a formatted number. For a sentence containing data, pass the value
  to a message like `Msg::Welcome(name)`. Formatting the sentence in Rust
  prevents translators from reordering it.
- Use `Text::untranslated("Draft")` for temporary UI copy and test fixtures.
  Check shipped screens with `Harness::untranslated_texts()` and use
  `Locale::Identity` to verify message keys. Data bypasses the audit.

## The three suite modes

Each mode runs the same tests (`cargo test --no-fail-fast` in `ui/`) with a
different set of extra checks. A change to the engine must pass all three:

| mode | how | what it adds |
|---|---|---|
| normal | `cargo test` | the tests themselves, and the frame checker wherever a test turns it on |
| check | `CRAFT_SCENE_STYLE=check cargo test` | after each pass, every element's resolved style in the scene equals the store's (`style::attribute::resolve`, verified), and incremental layout equals a fresh layout (`graph/scene.rs`) |
| audit | `CRAFT_AUDIT=1 cargo test --features audit` | each settled frame recomputes every reactive rule and compares it with its cached value (craft_planes' `__audit`, `pipeline.rs`) |

Then run the layout crate (`cd ../flat && cargo test`, and
`cargo check --no-default-features`) and the gallery
(`cd gallery && cargo test`). The gallery's `fuzz` test drives every page
with random input under the frame checker.

When a test fails only in one mode, the mode names the broken cache:
- check: style or layout went stale.
- audit: a reactive rule read something it does not track.
- normal: paint. Read on.

## Adding a test

Integration tests live in `ui/tests/`, one file per feature, each opening
with a `//!` comment that says what it covers. A test builds an app in a
`WebApp`, drives it, and asserts on the harness:

```rust
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Card }
impl Names<kind::Id> for Ids {}

#[test]
fn a_card_is_as_wide_as_it_says() {
    let mut app = WebApp::rx(400.0, 300.0, |_| {
        column().child(column().id(Ids::Card).w(px(200.0)).h(px(100.0))).into()
    });
    app.check_frames();   // every frame from here on is checked
    app.frame(0.0);
    assert_eq!(app.harness().bounds(Ids::Card).width, 200.0);
}
```

- Turn on `check_frames()` in any test that changes what is shown. It costs
  a full paint per frame and catches every damage bug the test can reach.
- Find elements by id (`Names<kind::Id>`) or by role and name
  (`Role::Button.named(..)`), never by position in the tree.
- Use `app.frame(t)` to advance time. Animations and transitions read it.
- `app.harness()` gives `bounds`, `text`, `texts`, `inspect` (style, layout
  parameters, bounds and state of an element and its ancestors), `svg`
  (the frame as SVG), `work` (what the last frames cost) and
  `text_contrasts`.
- A test for a bug should fail without the fix. Check that it does before
  committing.

Unit tests of a module's internals sit in that module (`#[cfg(test)]`).
Proofs live in `ui/proofs/` (Verus; see `../proofs/README.md` for the
verifier version), and a theorem's premises are checked at run time by the
checkers below.

## The frame checker

With `check_frames()` on, every incremental frame is compared with a fresh
full paint (`graph/frame/check.rs`). The comparison checks the premises of
`incremental_repaint_is_full_repaint` (`proofs/repaint.rs`):

1. every cached segment equals a fresh one;
2. outside the damage, every pixel shows the same stack of operations in
   both frames;
3. each damage rectangle replays, in paint order, every unit that meets it.

With compositing on, it also checks that the composited screen equals the
flat frame (`check_composite`). With update flashes on, it checks that the
flashes cover every pixel that changed (`check_flashes`). Pixel moves
(`debug::set_pixel_moves`, or `CRAFT_PIXEL_MOVES` set) are checked as
part of 2.

## Reading a failing frame

A failure panics with `an incremental frame differs from a full repaint:`
followed by one of these messages:

| message | what went wrong | where to look |
|---|---|---|
| `stale segment for El(..)`: cached, fresh | an element's paint input changed without being noted | the write that changed it, and its `note` call (`graph/content.rs`, `graph/styles.rs`); `invalidation::flags_for` |
| `pixel (x, y) outside the damage changes` | something moved or repainted where no damage was | `graph/frame/recompute.rs` (what changed) and `graph/frame/geometry.rs` (where it was and is) |
| `pixel (x, y) a move by .. lands on, outside the damage, ..` | a pixel move took pixels that were not a solid backdrop | `graph/frame/moves.rs` |
| `extents do not cover` | an element paints or hits outside its recorded extent | `graph/frame/place.rs`, `extent.rs` |
| `El(..)'s offset .. is not its corner's` | a run's shift or an element's place is stale | `graph/frame/moves.rs`, `graph/node.rs` (`at`, `own_at`) |
| `composite: pixel (x, y) ..` | a layer or the canvas under it differs from the flat frame | `graph/compositor/`, `COMPOSITOR.md` |
| `flashes: pixel (x, y) changed but no flash covers it` | a change did not record its flash, or the scope was misjudged | `graph/frame/flashes.rs`, `Graph::flashing_now` |

To narrow one down:
- Shrink the test until one frame fails. The element ids in the message
  are slots, so add `id`s to the elements involved and print
  `app.harness().inspect(..)` for them before and after the failing frame.
- Write `app.harness().svg()` to a file before and after, and compare.
- If the failure only appears with compositing, pixel moves or flashes on,
  turn the other two off to see which stage it is in.

## Where code goes

`graph.rs` and each module under `graph/` open with what they hold and the
invariants they keep. A change that breaks one should change the code or
the invariant, never neither. Some invariants are verified in place by
Verus. Their functions say so (`verified`) and must keep their specs, so
change one only with its proof.

New public API goes in the prelude only when an app needs it.
`API_INVENTORY.md` lists the surface, and `tools/api_inventory.py`
regenerates it.

## The performance gate

`tools/bench_gate.sh` (at the repository's root) counts the instructions of
the engine's and the UI's operations with callgrind, measures the gallery's
module, and fails where one grew over 5% from `tools/bench_gate.txt`. CI
runs it. When the growth is meant, or a cost fell, keep the new numbers
with `tools/bench_gate.sh --renew` and say why in the commit.

## Commits

One change per commit, with a message that says what changed and why. Run
the three suite modes, the layout crate and the gallery first. Don't
commit the `Cargo.lock` changes a local build makes in the example crates
(`tracker`, `desktop`, `gallery`, `compare-gpui`, `wasm-demo`, `gpu`).
