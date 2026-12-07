# craft_ui on craft_planes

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
