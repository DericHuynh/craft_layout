# craft

A GPUI-style UI framework for native and the web, its reactive engine and
its layout engine. Each crate is its own Cargo workspace; build it from its
directory.

| Directory | Crate | What it is |
|---|---|---|
| [`ui/`](ui/) | `craft_ui` | The framework: elements, styles (Tailwind-named builders), text, paint, compositing, a component kit. Start at [`ui/ARCHITECTURE.md`](ui/ARCHITECTURE.md). |
| [`ui/ide/`](ui/ide/README.md) | `craft-ide` | Native editor, project search, Git, terminal, Rust tools and optional VS Code extension host. |
| [`ui/scene/`](ui/scene/README.md) | `craft_scene` | craft_ui's element tree, inherited styles and layout as stages over an element space. |
| [`flat/`](flat/) | `craft_flat` | The layout engine: layout stored as topology, per-kind declarations and sparse solved sizes, solved incrementally and over threads. Stacks, wraps, grids, text, shapes and layout transforms ([`GEOMETRY.md`](GEOMETRY.md)). Its declarations as a host states them are `craft_flat::declare`. |
| [`reactive/planes/`](reactive/planes/) | `craft_planes` | Cells, keyed families, effects, async tasks and incremental collections. See the [engine guide](reactive/planes/README.md). |
| [`reactive/macros/`](reactive/macros/) | `craft_macros` | Model derives, scoped views, messages and component macros. |
| [`reactive/apps/`](reactive/apps/README.md) | `sheet`, `pulse` | A spreadsheet and a log monitor on `craft_planes` alone, for the command line. |
| [`reactive/check/`](reactive/check/) | `cargo-craft` | Cargo diagnostics for Craft projects. |
| [`space/`](space/) | `craft_space` | An element space: dense slots with generations, a tree's links and depths, and logs of what changed. |

The toolchain is pinned in [`rust-toolchain.toml`](rust-toolchain.toml).
The crates are `no_std` with `alloc`; `std` is a feature.

Design history is in [`docs/history/`](docs/history/). The standalone
`keru_layout` crate also builds from the repository root. Its layout
rules, examples, and conformance commands are in its
[`KERU_LAYOUT.md`](KERU_LAYOUT.md) guide. The Craft framework uses
`craft_flat` from `flat/`.

## Try a UI

To bind a struct's fields directly to controls, start with the
[structured model guide](ui/SCOPED_VIEWS.md#structured-models-and-two-way-bindings)
or run `cd ui && cargo run --example model_bindings`.

Use ordinary Rust structs and impls for scoped state. A method can return
a concrete builder like `Button<'b>` or `Element<'b>`. For a common
`View<'b>` result, the optional `#[view]` attribute converts each branch.
Implement `Component<'b>` to pass a struct directly as a child. Its
constructor can expose typed signals and methods to the parent.

```rust
use craft_ui::prelude::*;

#[view]
fn app(cx: &mut Ui) {
    let title = cx.input(String::from("Hello"));
    text_of(move |cx| &cx[title])
}
```

Run `cd ui && cargo run --example editor --features inspector` and open
`ui/target/editor.html` from the repository root. The [editor guide](ui/SCOPED_VIEWS.md)
covers state shared by methods, dynamic views, gallery starters and frame inspection.

## License

MIT ([`LICENSE`](LICENSE)).
