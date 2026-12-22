# Native Rust hot patches

## Automatic edits in ordinary views

For a local Linux debug session, run the gallery from `ui/desktop` with

```sh
cargo run --example gallery --features gallery-auto
```

Open Tasks, type a draft, and save any of these edits in
[`src/pages/tasks.rs`](gallery/src/pages/tasks.rs). Undo restores the compiled
behavior. There is no separate rule file, symbol registry, or patch compiler.

* Change `filter(|task| task.done)` to `filter(|task| !task.done)` in the
  ordinary `done` derivation. Both the progress bar and caption update.
* Change `String::from(cx[draft].trim())` to `cx[draft].trim().to_uppercase()`.
  The next Add click or Enter uses the new behavior. Saving never submits
  the draft.
* In `let completion = ...`, change `rx::row()` to `rx::column()` and
  `gap_3()` to `gap_4()`. Append
  `.child(rx::label(Text::untranslated("Live progress")))` before the
  semicolon. Live controls stay mounted. New literal children render in
  order and untranslated literals still appear in translation audits.

For a smaller standalone app, try [House Lights](examples/house_lights).
From `ui/examples/house_lights`, run
`cargo run --locked --bin desktop --features desktop,auto-reload`.
Select two seats, enter a guest name and leave the order open. Change
`checked_mul(24u64)` to `checked_mul(30u64)` in
[`src/lib.rs`](examples/house_lights/src/lib.rs). The two standard seats
now cost $60. Sales already recorded in the guest list keep their original
prices. Undo the edit to restore the $24 rate.

In your own crate, forward an `auto-reload` Cargo feature to
`craft_ui/auto-reload`. Start the watcher once in the crate that contains
the editable views. Keep it alive while the app runs.

```rust
#[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
let _watcher = craft_ui::hot::automatic!().expect("watch application sources");
```

The view keeps its usual Rust syntax. For example, these two versions can
replace each other even though the order of the input reads changes.

```rust
let total = cx.derive(move |cx| cx[units].checked_mul(5u64)?.checked_add(cx[fee]));
// After editing the line
let total = cx.derive(move |cx| cx[fee].checked_mul(4u64)?.checked_sub(cx[units]));
```

### What changes live

The compiler and the source reader share a [syntax pass](../reactive/macros/src/automatic.rs).
It turns supported portions of free `#[view]` functions with a leading
`&mut Ui` into typed data reads. The host keeps the original code, handles,
captures, graph and UI. No native library is loaded by this feature.

* For a directly bound `cx.derive(move |cx| ...)` or a local
  `move |cx: &mut rx::Ctx| ...`, the editable expressions include the
  boolean-field filter/count and trimmed-string forms above. A directly
  returned checked product can change its `u64` factor, exchange its
  original operands and switch between checked addition and subtraction.
  Overflow returns `None` and a failed product skips the second read.
* A final `rx::row()`, `rx::column()` or `rx::div()` builder can change
  direction, integer gaps from 0 through 12 and a trailing group of
  literal children, including nested rows, columns and
  `rx::label(Text::data("…"))` or `Text::untranslated` labels. A local
  builder must be consumed directly as a child or returned unchanged.
  Dynamic children and handlers form a fixed prefix. The movable part is
  limited to 256 nodes and 16 levels. Use the standard Craft `rx` and
  `Text` names and Rust `String` in these expressions.
* The watcher reads the crate's compiled list of Rust files under `src/`.
  It compares the complete remaining token streams and ordered sites
  against the executable. A parse error, an ambiguous view name in a file,
  a changed capture or another unsupported edit rejects the whole candidate.
  Rebuild to change arbitrary Rust, types, dependencies, generated code,
  modules, conditional compilation or the set of source files. Parsing is
  syntactic and does not resolve types, expand macros or evaluate cfg.
  Use a trusted local checkout. A successful save is no replacement for
  running rustc.
* Each graph takes the latest accepted snapshot at an outer flush.
  Disposed scopes lose their registrations. A sleeping window can skip
  saves, and a later mount sees the current values. Dropping the watcher
  restores the original values on the next outer flush. Keep this mode
  separate from native rule patches and dx sessions.

Run `python3 -B hot_reload/automatic.py` in `ui/gallery` for the staged
two-window source-edit test and complete catalog replay. The
[verification notes](../reactive/README.md#automatic-reload) link each
proof to its production code and list the assumptions.

### How to tell whether a save was accepted

The desktop watcher writes a rejected save to stderr with the prefix
`craft live:`. Keep that process output visible. The window continues
running the last accepted version. A change to a capture or unsupported
Rust expression can give a file-level compatibility error without a line
number. Use `cargo check` for compiler diagnostics.

For automated edits, use the [House Lights live test](examples/house_lights/tests/live.rs)
as an example. The test waits on the watcher from the same process that
mounted the app. Its editor writes a temporary copy and waits for a signal
before each save. The watcher can coalesce rapid saves.

| Result of `watcher.recv_timeout(wait)` | Meaning |
| --- | --- |
| `Ok(Ok(generation))` | The watcher published a snapshot. Flush the graph and check the rendered result. |
| `Ok(Err(reason))` | The save was rejected or superseded. Check the reason and verify the last good behavior. |
| `Err(RecvTimeoutError::Timeout)` | No report arrived within the wait. The save is unconfirmed. |
| `Err(RecvTimeoutError::Disconnected)` | The reporting channel closed. |

## Native code reload


Enable the `hot-reload` feature on `craft_ui`. It forwards to `craft_scene`
and `craft_planes`. A standalone reactive app can enable the feature on
`craft_planes` directly. Leave it off in shipped builds. Normal builds use
direct calls and have no devserver dependency.

## Small rule edits on Linux

A native debug build with `hot-reload` can watch a self-contained Rust file
and replace its computations in a running app. This path needs rustc in
`PATH`. The gallery already has a working example. From `ui/desktop` run

```sh
cargo run --example gallery --features gallery-rules
```

Open Tasks and type a draft. In `ui/gallery/src/pages/task_rules.rs` change
`done & present` to `!done & present`. Save to count open tasks. Change the
body of `uppercase` to `1` to capitalize the next submission. Undo both
edits. The host owns the draft, focus, models, labels and button. Edits
only change the count or the behavior of the next submission.

Only use this mode in a trusted checkout. Enabling the example opts into
native execution of saved source. The interface checks prevent several
classes of accidental incompatibility. They cannot sandbox code, detect
every change of meaning or recover from an aborting panic. Run this mode
separately from a dx session.

### Register a new rule

Write pure functions in a single dependency-free file. For example,
`prices.rs` can contain

```rust
pub fn total(price: u64, quantity: u64) -> u64 {
    price.saturating_mul(quantity)
}
```

In the host, declare the schema once. The following code is for a Linux
debug build with the feature enabled.

```rust
mod prices;
use craft_planes::hot::{Rule, Watcher};

static TOTAL: Rule = Rule::new(
    "checkout.total", 1, "total", ["price", "quantity"], prices::total,
);

fn main() -> Result<(), String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/prices.rs");
    // SAFETY: this local file and the Rust toolchain are trusted. The
    // only operation is pure, synchronous, panic-free scalar arithmetic.
    let watcher = unsafe {
        Watcher::start(path, include_str!("prices.rs"), &[&TOTAL])?
    };
    let mut cx: craft_planes::Cx = craft_planes::Cx::new();
    let product = cx.rule(&TOTAL);
    let quantity = cx.input(3);
    let amount = cx.derive(move |cx| cx[product].call(25, cx[quantity]));
    println!("{}", cx[amount]);
    // A standalone console host can block for the next edit.
    while let Ok(result) = watcher.recv_timeout(std::time::Duration::from_secs(300)) {
        if result.is_ok() {
            cx.flush();
            println!("{}", cx[amount]);
        }
    }
    Ok(())
}
```

In a UI, keep the watcher alive and let the normal task waker schedule
frames. Use `try_recv` for optional timings and diagnostics. The watcher
coalesces unread results. For release and other targets call the ordinary
function directly. The gallery guards the optional path behind
`rule-reload`, `debug_assertions` and `target_os = "linux"`.

### What can change

* Each public function accepts two named `u64` arguments and returns
  `u64`. Register every public function, using a unique static declaration
  for each logical ID. Private functions and private constants are allowed.
  Changing the names, types, argument order or exported set rejects the
  edit. For schema or semantic changes update the host, increment the
  schema and restart.
* The worker watches the directory for editor renames and writes, validates
  a snapshot, and builds a private library with generated C adapters.
  It verifies the ordered manifest and resolves the entire module before
  publication. A newer save during compilation supersedes the old build.
  A rejected edit leaves the last good functions active.
* Each graph pins its table through a pull, transaction and parallel
  evaluation. At the next outer flush it adopts the latest table and
  invalidates the registered functions from changed modules. This covers
  helper and constant changes. Ordinary reads, laziness, async cancellation
  and equality cutoffs control downstream work. A sleeping graph can skip
  intermediate versions. New graphs start on the current version.
* Cloned functions keep old libraries alive. Dropping the watcher restores
  the original implementation on the next flush. If 64 retired libraries
  remain pinned, further publication stops until references are released
  or the host restarts. No Rust captures, futures, strings, vtables or
  graph references cross the boundary. Never spawn threads, register
  callbacks, use thread-local destructors, unwind or retain state in a rule.
* The rule path has no mechanism to patch the host itself. Rebuild for
  edits to unrelated Rust files, signatures or state layouts. The separate
  Subsecond workflow below supports broader trusted development edits.

### Benchmark the mounted gallery

The [gallery results](../docs/research/graph-patches/GALLERY.md) include
the split-crate control, per-edit timings and measurement limitations.

From `ui/gallery` run one or both commands on Linux.

```sh
python3 -B hot_reload/rules.py --repeats 10 --output checked.csv
python3 -B hot_reload/rules.py --repeats 10 --live-frames --output live.csv
```

The editor writes a temporary source copy. Both runs use two full gallery
windows in one process, verify the first frame, and replay all component
cases. Checked frames also run the renderer's incremental-versus-full paint
comparison. `--live-frames` leaves that extra check on the second window
only. Times measure native headless rendering. The save-to-frame interval
includes writing the file and waiting for the driver's frame marker.
The verified interval additionally checks focus, layout, accessibility,
state and the sibling counters. The two final submission stages include
extra interaction checks and are excluded from timed edit summaries.

To compare a smaller binary crate with the existing Subsecond path,
run `python3 -B hot_reload/split.py` with dx 0.7.10 installed. This stages
a separate resident host crate, while keeping the same catalog and
four edits as `hot_reload/test.py`.

## Subsecond for broader body edits

**Compatibility limit.** Craft decides which graph nodes to refresh after
Subsecond installs the native patch. Even a body-only edit can reorder
captures without changing their types, size or alignment. Restart when
changing captures, their order of use, signatures or stored types. A broad
refresh cannot repair an incompatible call. See the
[compiler examples and proposed design](../docs/research/graph-patches/README.md).

Use the Dioxus CLI 0.7.10 on a trusted development machine. For a Linux
app whose editable functions live in the binary crate, run this from
the app's Cargo directory.

```sh
dx serve --platform linux --renderer native --hot-patch --open false
```

If the app exposes its own `hot-reload` feature, pass
`--features hot-reload` too. The CLI compiles the binary and watches for
edits. A normal `cargo run` has no patch producer. Changing a dependency,
including Craft itself, can require a full rebuild.

## Isolate a computation edit

Call `craft_ui::hot::watch_sources!();` once at the start of the binary's
`main`, before creating graphs or mounting a window. Planes-only programs
can use `craft_planes::hot::watch_sources!();`. This is a no-op outside
native debug builds with the feature enabled.

```rust
fn main() {
    craft_planes::hot::watch_sources!();
    craft_planes::root(|cx| {
        let price = cx.input(12);
        let total = cx.derive(move |cx| cx[price] * 3);
        let available = cx.derive(move |cx| cx[price] > 0);
        cx.effect(move |cx| (cx[total], cx[available]), |_, pair| println!("{pair:?}"));
        cx.flush();
        // A long-running host flushes again on each wake.
    });
}
```

Editing the multiplier from `3` to `4` starts at `total`. Its readers
see the new result. The cached value of `available` survives, even though
both computations read `price`. Changing the input itself still updates
both. An edited rule can switch inputs while returning an equal value.
Planes updates its subscriptions and stops there.

### Which edits can follow the graph?

* A direct closure body in `cx.derive`, `cx.derive_in_place`, or the
  computation argument to `cx.effect` can change. Keep its method name at
  the same line and column. Several bodies can change together. Every
  edited site must have a matching live synchronous registration.
* Each registration maps a Rust caller location to every live slot it
  produced. A flush queues those slots through the graph's ordinary dirty
  queue. An unread derivation stays lazy. Disposing a scope removes its
  entries, including slots that may later be reused. Parallel flushes and
  separate windows consume revisions independently.
* The CLI can relocate unchanged code. The source reader compares the
  snapshots compiled into the old and new binaries. Only changed files
  need parsing. The classifier checks the text outside the allowed bodies
  exactly. Moving a site, changing an ordinary helper or mixing in an
  event handler edit therefore takes the conservative path. Without a
  source reader the conservative path is always used.
* The snapshot covers regular Rust files under the application package's
  `src/` directory. It embeds their source in the development binary.
  Keep each patch within that tree. Restart for dependency, build-script,
  generated-source or external macro edits, particularly when mixed with
  a direct edit. These inputs are outside the snapshot. Only use compatible
  body edits. Syntax comparisons cannot verify Rust type layouts.

This narrows the runtime work after loading a patch. The CLI still builds
and links the patch library for its compilation unit.

## What stays live

The runtime exists once per process. Each graph sees a new code revision
at its next outer flush. The normal window task waker brings an idle app
back to the event loop. A custom host should call `cx.flush()` when notified
through `cx.on_wake`. Keep UI state above any builders that can be replaced.
A standalone `Scene::new` applies queued patches on its next resolve or
layout read. A shared scene follows its host's flush.

```rust
use craft_ui::{prelude::*, rx::components::Button};

#[view]
fn counter(cx: &mut Ui) {
    let count = cx.input(0_u32);
    let doubled = cx.derive(move |cx| cx[count] * 2);
    column()
        .child(text(move |cx| Text::data(cx[doubled].to_string())))
        .child(live_view(move |_| {
            Button::new(Text::untranslated("Add one"))
                .on_click(move |cx| cx[count] += 1)
                .into()
        }))
}
```

* Edit the multiplier. A cached derivation refreshes even with no new
  input. Bindings publish the new result. Unchanged values still stop
  effect delivery. Button clicks, binding change listeners and watchers
  use the revised callback on their next delivery. A reload never
  synthesizes an input event.
* Edit a structural builder. `dynamic` also tracks its builder's code
  identity. `live_view` is the same mechanism for a child that has no
  application key. The scope owner survives. The replaced subtree loses
  its local state, focus, tasks and handlers. Move durable models outside
  the builder. In a local Planes graph use `cx.live_scope(|cx| ...)`.
* For localized edits, ordinary bindings determine whether layout or
  paint needs updating. Unclassified patches also refresh retained paint,
  inherited styles and intrinsic measurements.
* A plain `FnOnce` mount has already consumed its captures. Wrap static
  structure in a replayable builder when it needs to change. The runtime
  cannot recreate arbitrary consumed values. Already boxed callbacks need
  a typed boundary **before** erasure. Running futures, arbitrary collection
  reducers and changes to the application entry point need a new scope or
  a restart.

## Structural edits and conservative refreshes

[Subsecond 0.7.10](https://docs.rs/subsecond/0.7.10/src/subsecond/lib.rs.html)
does not emit a stale-caller error from `HotFn::try_call`. Craft uses the
graph's ownership tree. A builder's identity is the current address of a
typed function item. Captures travel as arguments, avoiding Subsecond's
special handling of pointer-sized closures. The parent subscribes before
its descendants. When a parent changes, normal disposal retires children
first. Pending effects for disposed children cannot rebuild them again.
Application panics keep their usual behavior.

A conservative refresh can replace more scopes than the edited one
because Subsecond can relocate unchanged functions. It also rechecks
live synchronous computations. A localized patch leaves structural
boundary identities alone. Calling `hot::request_reload()`
exercises invalidation and forces boundary replacement without loading
new code. It is useful for tests, but cannot verify live patch delivery.

## Limits and trust

Native debug builds only. The connector accepts a loopback devserver
and filters by process and build ID. A patch loads native code with the
app's privileges. These checks do not authenticate a local compiler.
Use only a trusted local CLI. Keep captures, type layouts, signatures,
ABI and suspended futures compatible. Restart for changes to any of them.
The loader keeps previous patch libraries alive. Restart long sessions
if memory grows. WASM and release builds have no patch dispatch.

## Full-gallery verification

From `ui/gallery`, run `python3 hot_reload/test.py`. This builds a temporary
copy of the complete gallery as the final executable crate, including its
localized resources, build script and test catalog. The driver opens a
headless window, adds a task and leaves a second draft focused. It edits
the completion predicate and undoes the edit. Both times it checks that
the independent task-list rule and dynamic priority tags did no extra
work. It then edits the predicate and Add handler together.
It checks the caption, accessible progress text, focus and draft before
clicking the existing Add button. The first submission must be uppercase.
After undoing the edit the next submission must retain its original case.
The driver then toggles a task, navigates, resizes and replays the catalog.
Every stage must report the same process ID. The check uses the native
headless renderer. Allow several gigabytes of temporary space for the
debug executable, incremental objects, linker output and patch libraries.
The test defaults to `CARGO_PROFILE_DESKTOP_DEV_DEBUG=0` to reduce library
size. Debug assertions stay enabled. Set it to `1` for line tables.
