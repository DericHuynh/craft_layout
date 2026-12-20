# craft_ui on craft_planes

> **Historical.** The port of craft_ui's view layer onto craft_planes, done. What runs is in `ui/ARCHITECTURE.md`.

craft_ui's view layer (`src/rx`, about 12,700 lines, and the modules that
reach the reactive root: `app`, `window`, `tasks`, `held`, `env`) runs on
craft_reactive. This moves it onto craft_planes: the engine with families,
the Verus models and shipped proofs, the oracles. Branch `ui-planes`.

## Decisions (2026-12-07)

- **Handles stay borrow-checked.** Components get a `Fresh` context:
  `Cx<Local, Fresh<'static, 'b, 'p>>`. A handle made in scope `'b` cannot
  outlive it (a compile error, as craft_reactive's `&'b` handles), and is
  `Copy` (an id, not a reference). The root is one `Fresh` context whose
  lifetimes are cast to `'static` once, to live in `rx`'s thread-local, as
  `rx` does with craft_reactive's today (one audited `unsafe` place:
  `Cx::__fresh_root`).
- **Swapped in place.** `rx`'s public API (`Ui<'b>`, `View<'b>`, `cx[h]`,
  `cx.input`, `derive`, `effect`, handlers) is kept as close as the engine
  allows; the UI suite is the oracle at each step.

## What changes for code using `rx`

| craft_reactive | craft_planes |
|---|---|
| `Ctx` (the root's, given to every rule and handler) | `Ctx<'b>`: the context of the scope the rule was made in (a child's handles do not type-check in its parent's context) |
| `&'b Input<'static, T>` | `Input<T, Fresh<'static, 'b, 'p>>` (`Copy`) |
| `Scoped<'b, 'p, ..>`, `Child` | `Cx<Local, Fresh<..>>`, `Scope` |
| `HandlerId<E>` | `Handler<E, B>` |
| `dispose_scope`, `untracked`, `poll_delivered` | `dispose`, `untrack`, `poll_ready` |
| `cx.entry(c, &k)` (model cells), `Entry` indexing | `cx.cells_of(c, &k)`, `Entry::get`/`get_mut` |
| `set_optimistic` outside an action | an error: in an action only |

## Engine work it needed (done, `reactive/planes`)

- Tasks, actions, optimistic writes and the boundaries build without
  `std` (craft_ui's wasm build); async cells stay `std` (they stop a rule
  by unwinding). `tests/tasks_core.rs` runs without `std`.
- `__fresh_root` (the root, `'static`), `flat` (one lifetime per scope's
  context), `within` (a parent's handle typed as a child's: handles are
  invariant in their brand, since the stamp is the brand's associated
  type), `Handler::unscoped` (the element graph keeps every handler's id
  and calls it from the root; ids are checked when called).
- `enter`, `handler` and `call` for every brand; a fresh context's
  `scope`/`scope_in` return a `Child` (ends a scope, parents others, never
  entered: it is typed by its parent's brand).
- Two soundness holes found on the way and fixed: handles were covariant
  in their value type (an `Input<&'static str>` taken as
  `Input<&'short str>` stored a dangling reference); and a fresh context's
  flush ran effects' applies inside whatever scope was building, so a
  cell an apply made could die before its handle (a stale read of another
  cell). The first is also fixed on `units-api`.

## Status

In progress: `Ctx` is now `Ctx<'b>` everywhere (rules get their scope's
context; free functions take `Ctx<'_>`), reference handles are `Copy`
handles, `Ui`/`Sub`/`enter`/`scope_under` are on the new engine. Next:
`lists.rs` (`Chain`, `Projection`, `Entry` on planes' collections),
`bind.rs` (`Bindings`), `layout.rs` (`Draft`, `Projection`),
`components/mod.rs` (`Bound`: a dynamic place, on planes' `Index`/`IndexMut`
with lenses), then the compiler's list.

## Steps

1. craft_planes: `Cx::__fresh_root()` (the root, `'static`), and whatever
   `rx`'s kernel needs that it lacks (found as the port goes).
2. `rx/mod.rs`, `root.rs`: `Ui<'b>`, `Sub<'b, 'p>`, `Ctx<'b>`, the root,
   `rule`, `enter`, contexts carried into closures.
3. The element layer: `element.rs`, `bind.rs`, `mount.rs`, `switch.rs`,
   `lists.rs`, `regions.rs`, `layout.rs`, `place.rs`, `on.rs`.
4. `tasks`, `actions`, `held`, `text_input`, `virtual_list`, `shared`.
5. The components (`rx/components`), the kit, the examples, the tests.
6. The suite green; Miri on `rx`'s tests; the wasm build and its size;
   instruction counts on the UI benchmarks against craft_reactive.

Then FAMILIES.md §3.10 (layout as a derived family: one owner for the
reactive root and the element graph) has the engine it was written for.

## Layout and style on craft_planes (`ui/scene`, 2026-12-07)

FAMILIES.md §3.10's ownership change, built standalone while `rx` is
ported: `craft_scene` keeps the element tree in craft_planes collections,
the inherited style as a projection (the `attribute.rs` equation, cut off
where values stop changing) and layout as a projection whose rule owns the
`LayoutTree` and publishes moved rectangles. A rule reading
`bounds_of(el)` pulls layout and reruns only when that rectangle changes.
A random test checks every style and rectangle against a from-scratch
build. `ui/scene/README.md` has the plan for moving `graph::Elements`, the
caches, `Graph::solve` and `sync_bounds` onto it once `rx` builds.
