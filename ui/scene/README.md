# craft_scene: style and layout in craft_planes' graph

FAMILIES.md §3.10 (U2) built for craft_planes: craft_ui's element tree,
its inherited styles and its layout as keys of the one reactive graph, so
rules read layout facts as ordinary dependencies. Generic over the style
language (`Grammar`; craft_ui's is `Params`, `../src/graph/scene.rs`) and
tested against from-scratch builds. It is craft_ui's only layout: it lays
out with craft_flat (`src/flat.rs`), and with craft_layout (`src/adapter.rs`)
inside the scene where an element uses what craft_flat lacks. How it fits
the rest is in `../ARCHITECTURE.md`.

Build with the pinned nightly (`rust-toolchain.toml`, as `reactive/`):
`cargo test`, and `cargo test --features oracle` to check craft_planes'
Verus-model invariants on the graph after every step of the random test.

## The shape

As designed (2026-12-09), against craft_ui before the scene; layout has
since moved from the craft_layout adapter to craft_flat.

| craft_ui today (`ui/src/graph.rs`, `pipeline.rs`) | here |
|---|---|
| element properties in the layout node's context, set by `graph::set` | `Scene::nodes`, `Scene::children`: keyed collections in the `Cx` |
| `rules_cache`, `text_cache`: hash maps filled on demand, `attribute::edited`, `forget_below` | `Scene::resolved`: a projection; its rule walks down from the elements changed since its last run (`Draft::changed`), going below an element only when its value changed |
| `graph.solve()` in the pipeline's layout phase | `Scene::bounds`: a projection whose rule keeps the scene as a craft_layout `TreeAdapter` (`src/adapter.rs`: links, parameters, tickets, last rectangles by element), applies the changed elements, styles and child lists with the adapter's `register_*` calls, solves with `solve_layout_incremental` (craft_ui's own path), publishes moved rectangles |
| `sync_bounds` copies rectangles into cells, then another pass | `scene.bounds_of(cx, el)` in any rule: pulls layout if it is out of date; the rule reruns only when that rectangle changes |
| text measured with the style the frame resolved | `Grammar::measure` gets the element's resolved style: a font change remeasures exactly the text whose resolved style changed |

## What the tests show (`tests/scene.rs`)

- Reading a rectangle lays the scene out; nothing else does (no layout
  run before the first read).
- A color on a container reruns only the readers of styles below it; no
  rectangle is published. A font on a container remeasures its text and
  reruns the readers of the rectangles that moved.
- One edit in a 1,000-row list: one style computed, one layout node
  updated, nothing added; an insertion at the front adds one node.
- `incremental_equals_from_scratch`: 40 seeds × 60 random batches (insert,
  restyle, recontent, move, remove subtrees, theme, window): every resolved
  style and rectangle equals a fresh scene built from the same inputs, and
  no entry outlives its element. This is rule 1 for projections, which
  `Cx::__audit` does not yet cover (it audits derived cells and members).
  `incremental_equals_from_scratch_on_craft_flat` runs the same batches on
  craft_flat, and `craft_flat_equals_craft_layout` compares each batch's
  rectangles between the two engines.

## Into craft_ui: where it stands

- **craft_ui lays out from the scene, on craft_flat: its only layout.**
  The layout phase takes every rectangle from the scene's `bounds`: the
  store writes each edit through to the scene's families as it makes it,
  and the rectangles a pass changed (its log of `bounds`) come back. The
  scene lays out with craft_flat (`src/flat.rs`) where craft_flat carries
  the tree, and with its craft_layout adapter where it does not (an
  element using what craft_flat refuses, `SceneStats::flat_uncarried` says
  what); `CRAFT_FLAT_REPORT=1` prints which laid each pass out. The
  store's own solve, craft_flat on the store and the `CRAFT_LAYOUT` engine
  switch are gone (2026-12-09): the store keeps no solver records.

- **The scene is a `TreeAdapter`.** The layout rule no longer copies the
  scene into a `LayoutTree`: it keeps what the solver walks by element and
  reports each edit it applies (`register_child_attached`, `_moving`/
  `_moved`, `_removing` + `register_children_change`, `register_node_change`,
  `register_content_change`), the incremental solve craft_ui's `Elements`
  runs today, driven by the graph's change log.
- **Written through (`ui/src/graph/scene.rs`).** craft_ui's element store
  writes each edit to the scene as it makes it (a parameter-level
  `Grammar`: the element's own style, text measured by its `Node`).
  `CRAFT_SCENE_STYLE=check` asserts every resolved style equal to a walk
  of the store's own equations, across the UI suite.

## Into craft_ui: the plan

In order; each step keeps the UI suite green.

1. **Finish `rx` on craft_planes** (`../../docs/history/PLANES.md` steps 3–6). Note: the
   branch builds only on `nightly-2026-08-29`; stable 1.97 overflows in
   the trait solver at `reactive/planes/src/shared.rs` (`Writer::write`,
   E0275) when built from `ui/`.
2. **craft_ui's `Grammar`.** `Style` = an element's `StyleRefinement`
   after its conditions (hover, focus, group, …) are applied; `Inherited`
   = `(RulesNode, ResolvedText)`, the two attributes `graph.rs` implements
   `Inherit` for today; `params` = `Graph::resolve_rules`' output into
   `LayoutParams`; `measure` = the `TextSystem`'s shaping. Conditions read
   state bits, which become inputs keyed by element (U1's attributes,
   moved from the graph into the `Cx`).
3. **The element graph's tree becomes the scene.** `graph::Elements`'
   links and params go to `nodes`/`children`; `rules_cache`, `text_cache`,
   `condition_epoch`, the stale lists and `take_moved` go; `Graph::solve`
   is the bounds rule. Focus, hit testing, accessibility and the harness
   read `bounds` (out of a rule: `cx.get` brings it up to date).
4. **Bindings compute attributes instead of delivering them.** Today a
   binding's delivery sets an attribute in the projection phase, which
   writes no cells (FAMILIES §3.8's law). Once attributes are keys, the
   element's attribute is the binding's compute read by the scene's rules
   (a pull, no delivery). A rule that reads a rectangle whose element's
   style it computes is then a cycle the graph sees: that is U3, a
   declared delayed read (last frame's value) with a bound, in place of
   the pipeline's 64 passes.
5. **`sync_bounds`, the outputs phase and the caret's write-back go**:
   `caret_places` becomes a projection over the text layout, like
   `bounds`.
6. **Paint as a projection over `bounds` and `resolved`** (U4): a
   segment per element, the compositor reading its changed keys.

## Known limits of the prototype

- The layout rule reads `resolved` whole, so it runs after any style
  change, a color included (it then hands the tree equal parameters, which
  craft_layout cuts off: `published: 0`). A `params` projection between
  them, with its own cutoff, would leave it asleep; measure first.
- Reordering a parent compares its listed children with the tree's: O(its
  children) per edit under it.
- `Cx::__audit` should learn projections: rerun a producer into a scratch
  collection and compare. Until then the from-scratch test is that check.
- `Local`/`Dynamic` contexts only; craft_ui's `Fresh` brand needs the
  handle types generic over `B` (mechanical).
