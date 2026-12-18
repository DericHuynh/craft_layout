# craft

A GPUI-style UI framework for native and the web, its reactive engine and
its layout engine. Each crate is its own Cargo workspace; build it from its
directory.

| Directory | Crate | What it is |
|---|---|---|
| [`ui/`](ui/) | `craft_ui` | The framework: elements, styles (Tailwind-named builders), text, paint, compositing, a component kit. Start at [`ui/ARCHITECTURE.md`](ui/ARCHITECTURE.md). |
| [`ui/scene/`](ui/scene/README.md) | `craft_scene` | craft_ui's element tree, inherited styles and layout as stages over an element space. |
| [`flat/`](flat/) | `craft_flat` | The layout engine: layout stored as topology, per-kind declarations and sparse solved sizes, solved incrementally and over threads. Stacks, wraps, grids, text, shapes and layout transforms ([`GEOMETRY.md`](GEOMETRY.md)). Its declarations as a host states them are `craft_flat::declare`. |
| [`flat/planes/`](flat/planes/) | `craft_flat_planes` | craft_flat hosted in the reactive graph as a structural family. |
| [`reactive/`](reactive/) | `craft_reactive`, `craft_planes` | Fine-grained reactivity: cells, rules, keyed families, effects ([`reactive/FAMILIES.md`](reactive/FAMILIES.md)). |
| [`space/`](space/) | `craft_space` | An element space: dense slots with generations, a tree's links and depths, and logs of what changed. |

The toolchain is pinned in [`rust-toolchain.toml`](rust-toolchain.toml).
The crates are `no_std` with `alloc`; `std` is a feature.

Design history is in [`docs/history/`](docs/history/). The layout engine
craft_flat replaced, `craft_layout` (a fork of
[keru](https://github.com/kekelp/keru/)'s layout crate), is in this
repository's git history.

## Try a UI

Use `#[view]` on functions, scoped state structs and impl blocks to infer
the scope lifetime. Eligible state gets Clone and Copy automatically, and
can be passed into child scopes. A `#[view] impl Component for State` gives
a value a default presentation so it can be used directly as a child.
Its constructor can expose typed signals and methods to its parent.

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
