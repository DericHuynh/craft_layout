# Building an application with the gallery components

The [gallery shell](../gallery/src/app.rs) uses the same controls as its stories. Start with the fields that should outlive a page. Put them on a model owned by the shell, then pass the relevant handle to a child. A control can also own a local value.

```rust
use craft_ui::{prelude::*, rx::components::{AppShell, Field, Sidebar, TextInput, Toggle}};

#[derive(Clone, PartialEq, Model, ModelDefault)]
struct Navigation {
    query: String,
    rail: bool,
    #[initial(272.0)]
    width: f32,
}

#[view]
fn explorer(nav: Bind<Navigation>, name: Text, search: Text, resize: Text) {
    Sidebar::new()
        .label(name)
        .rail(nav.rail)
        .resizable(nav.width)
        .resize_label(resize)
        .overlay_below(700.)
        .header(TextInput::new(nav.query).search().label(search))
        .search(nav.query)
}

#[view]
fn shell(cx: &mut Ui, name: Text, search: Text, resize: Text, collapse: Text) {
    let nav = cx.model(Navigation::default());
    AppShell::new()
        .sidebar(explorer(nav, name, search, resize))
        .content(Field::labelled(collapse).control(Toggle::new(nav.rail)))
}
```

Pass translated messages as the four labels. For keyed destinations, add `.selection(nav.open)` and `.items(...)` before supplying labels or a custom renderer. See [collection bindings](collection-bindings.md) for a complete mail menu. The gallery also uses `.on_select()` to remember which pages have been visited. That cache belongs to the application.

## Choose a binding

| Intent | Example | Behavior |
|---|---|---|
| Private state | `Toggle::new(false)` | State lives as long as the component |
| Shared state | `Toggle::new(prefs.compact)` | Both sides edit the same field |
| Observe user input | `.on_change(…)` or `.on_resize(…)` | External writes refresh the UI silently |
| Disable while busy | `.disabled_by(prefs.pending)` | Restrictions compose with other rules and permissions |
| Read a projection | `.title_with(move \|cx\| cx[nav.open].item_text())` | The header tracks the selected destination |
| Edit a required value in a picker | `Select::new(scope.optional())` | Clearing a required value is refused |
| Follow a host default | `Select::new(prefs.language).fallback_with(selected.read())` | Clearing returns to the default without persisting it |
| Preserve a hidden child | `.visible_if(shown)` | The mounted control retains its state |

Use [scoped views](../SCOPED_VIEWS.md) for nested fields, computed methods, two-way projections and scope boundaries. `Bind<T>` is view syntax. Use the explicit handle type in long-lived Rust structs. Existing closure properties and split bindings remain available for application-specific policies.

## Layout, actions and tests

- Use `AppShell` for the header, navigation, scrollable content, inspector, footer and toasts. Supply a `ScrollArea` where scrolling belongs. Use `.below(700., …)` for style changes and `cx.window_below(700.)` for behavior. The gallery keeps separate theme providers for preview content and shell controls.
- [Part styles and theme defaults](component-parts.md) control guides, handles and row states. A larger interaction target can share the same fine visible guide. [Workspace](../gallery/src/pages/workspace.rs) shows a dock.
- Declare the localized label, icon and shortcut once with `#[derive(Action)]`. Dispatch from a button, menu or command palette. [Controls](../gallery/src/pages/controls.rs) routes commands to a dialog. [Action tests](../tests/action_field_dx.rs) also show requirements, remapping, field errors and initial focus.
- [Testing](../TESTING.md) covers interaction contracts, matrices and update traces. [The shell matrix](../gallery/tests/shell_contracts.rs) exercises desktop and phone navigation in English, Spanish, Arabic and Japanese. Trace labels identify the projections registered by the test.

## Measure the real shell

From `ui/gallery`, run the same example on each checkout with the same compiler, CPU and profile.

```sh
CRAFT_THREADS=1 CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=off \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=32 cargo run --release --no-default-features \
    --example bench_gallery -- 31
```

The [benchmark](../gallery/examples/bench_gallery.rs) creates a fresh 1280 × 820 window for each sample, drives nine interactions and checks the resulting state. It excludes teardown, assertion time and embedded replay fixtures. Three warmups precede timed samples. Five additional runs count successful allocation and reallocation requests and requested bytes. The byte count includes temporary allocations and full new sizes on reallocation. Peak live memory requires a separate measurement. Native headless timings end at frame encoding, before browser or GPU presentation.

### Continuous resize

Run the [resize benchmark](../gallery/examples/bench_resize.rs) from the gallery directory.

```sh
export CRAFT_THREADS=1 CARGO_PROFILE_RELEASE_OPT_LEVEL=3
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=32
cargo run --release --no-default-features --example bench_resize -- 32 --check
cargo run --release --no-default-features --example bench_resize -- 32 --compositor --check
```

After a warmup cycle it repeatedly drags the actual captured separator from
240 to 300 logical pixels and back. A separate run resizes the window from
1160 to 1400 pixels and back. Each cycle dispatches 120 inputs. Each frame
must be encoded and both the navigation and content widths must match the
requested geometry. An update that never rendered fails the run.

The optional `--check` fails if either workload has a nearest-rank p99 of
4 ms or more. All measured frames count, including the slowest. The CSV also
reports the maximum and the counts reaching 4 ms and exceeding the 8.33 ms
interval at 120 Hz. The simulated clock advances without sleeping. Wall
time includes input dispatch, layout, painting and encoding. Measuring
display cadence requires a host that presents frames.

For a trace, set `CRAFT_RESIZE_TRACE=resize.csv`. The trace records input
and frame time for each step, with main-thread CPU time available on Linux.
It writes the samples after each workload. Set `CRAFT_RESIZE_STAGES=1` for
a separate run with mean values and call counts by stage on stderr. Stage
timings nest, so adding them together double-counts work. Use quiet cores
for comparisons and keep the release profile and compositor mode identical.

To check incremental output independently of performance, compare the same
sequence with a fresh layout and full paint. This instrumentation adds
substantial work. The [sidebar](../tests/sidebar_frames.rs) and
[window resize](../tests/resize_frames.rs) tests also cover device scale
changes, transforms, newly visible content and composited scroll layers.

```sh
CRAFT_SCENE_STYLE=check cargo run --release --no-default-features \
    --example bench_resize -- 1 --validate --compositor
```
