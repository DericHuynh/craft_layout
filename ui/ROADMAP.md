# Roadmap to 10/10

An evaluation of craft_ui as of 2026-12-12, and the work that would take
each area to 10/10. Scores are judgments drawn from what was built,
measured and debugged in this repository; the checklist under each area is
the goal. Tick an item only when its stated check passes.

| Area | Now | Main gap |
| --- | --- | --- |
| Architecture | 9 | Two element records |
| Performance | 8 windowed, 4 mount-all | Lists that mount every row; mount cost; no budget in CI |
| Correctness | 9 | Gallery not under the checker; compositor unproved |
| Maintainability | 9 | Files split by stage and concern, invariants at each top; one architecture page and a contributor guide (§4) |
| API and developer experience | 6 | View/Element split; incomplete helpers; no built-in devtools |
| Build and tooling | 5 | 7.18 MB wasm; slow suites; no CI |
| Platform coverage | 7 | Desktop parity; accessibility and RTL gates |

Order: performance cliff and budget (§2), then A4 and the module splits
(§1, §4), then the API (§5), then build and tooling (§6), then devtools and
fuzzing (§3, §5).

## 1. Architecture (9 → 10)

One reactive graph from state through style, layout and paint is the
strongest part. What is left is finishing and removing.

- [ ] **A4: one element record.** `Elements` and the `Graph` paint
  columns stop repeating what the store holds; `Graph` keeps window state
  only. Check: no per-element field lives in two places (grep the record
  types); suites green.
  Done so far: the store keeps the scene's resolved handle, not copies
  of it; token readers, kept styles, flash scopes, reading orders and
  live-region text moved from window maps onto the element's record
  (`Extra`). Left: the scene's `Own` (style, kind, scroll axes, anchor)
  is an interned copy of the record's fields that the scene compares to
  see a change; it goes when the scene reads the record and is told of
  changes instead. `made_at` stays a devtools side table.
- [x] **A3: corners and sizes in the rectangle record.** Glue folded in.
  Check: the rectangle record is the only geometry store; suites green.
  Done: `Rects` holds each slot's published base and the engine's own
  corner and size (`Placed`) side by side; one `rebase` moves both when a
  run's membership changes, so the glue's separate `corners`, `sizes` and
  `placed` columns are gone. A rebuild unplaces every slot at once (an era
  stamp), not slot by slot.
- [ ] **A5: declaration column (O4).** Check: shared declarations stored
  once per site; memory bench shows the drop.
- [x] **One move mechanism.** `Elements` hands paint one list of
  whole-pixel moves (`Move`: a run, or one element); `take_moved` takes
  each through `apply_move`, which shifts a run at once where its parent
  keeps an index of it and otherwise carries its rows, to slide in place
  or be queued. A row's offset is set from its corner, and the frame
  checker checks every built element's offset against its corner after
  each frame. The Verus theorem covers the canvas-move form
  (`moved_repaint_is_full_repaint`) and the damage-only form
  (`damaged_row_keeps_the_rest`).
- [ ] **R4: per-row sharing.** Template rows share layout and paint
  records. Check: per-row memory at 5,000 rows measured and recorded in
  PERFORMANCE.md, below the target set in §2.
  Route: `docs/design/HoleComponentRearchictecture.md` §11. Step 1 (hole
  analysis) and step 2 (layout fragments beside elements: 66% of subtree
  layouts shared on the inbox row, checked by an oracle) are done. Step 3
  (rows without elements: long template lists mount only the rows near
  the window, 65 elements for 1,000 rows against 10,677) is done.
- [x] **A7: ownership as built** written down (the §4 design record).
  `docs/design/OWNERSHIP.md` §4: who owns what, as a table, and the
  original plan with why it was dropped.
- [x] **Parallelism decided (Q, A6).** Either 3× at 4 threads on every bench
  operation, or the pool removed from the passes it does not speed up.
  Check: the bench table for 1 and 4 threads in PERFORMANCE.md.
  Decided: no 3× target. The pool stays on style and the layout solve,
  the two passes that use it (mount −6 to −16%, filter −10% at 5,000
  rows); the rest is sequential per-edit work within noise. A6 dropped.
  Table and reasons in PERFORMANCE.md, "Threads".

## 2. Performance (8 windowed, 4 mount-all → 10)

The route to most of this section: **every view is a template** (T1–T6
below). Today only `for_each_in(..).template` rows share structure; any
view that holds an id, a transition, a nested `show` or list, a scroll
container, a canvas or a component falls back to mounting each element
on its own. Making the template path general, and the only path, gives
every repeated structure (list rows, cards, table cells, components used
twice) one copy of its structure, styles and rules, with each use paying
only for its props.

- [ ] **T1: nested regions in a template.** `show`, `for_each` and keyed
  regions inside a template become sites whose branches are templates of
  their own; each use holds which branch it shows and its own rows.
- [ ] **T2: components as templates.** A component (a function of props
  to a view) compiles once per definition; each use is a key, and its
  props are that key's input cells. Rules take props through the key
  instead of capturing them, so one compiled rule serves every use.
- [ ] **T3: per-use parts as members.** Ids (made from the key under the
  site's name), transitions, bounds and node refs, overlays and anchors,
  scroll offsets, canvas painters and flash scopes become family members
  per use instead of reasons not to share.
- [ ] **T4: static parts once.** What reads no props and no cells (the
  fixed 95% of most components) is computed once per definition: resolved
  style, text shaping (F3, done), and the subtree's layout and paint
  segments when its constraints are equal (F5: shared subtrees, placed by
  translation).
- [ ] **T5: one path.** The per-element mount path goes; every view
  compiles. Check: `mount.rs` mounts only through sites; suites green.
- [ ] **T6: measured.** Per use of a typical card or row: memory, mount
  time and update time, before and after, recorded in PERFORMANCE.md;
  target of ≥ 90% of the per-element cost shared.

- [ ] **Fast mount-all lists.** Filter, mark, insert and remove on 1,000
  mounted rows under 5 ms (now about 36 ms for filter). Either:
  - [ ] lists in a scroll container whose height is bounded virtualize by
    themselves, or
  - [ ] mount-all lists get the same row reuse and bulk paths as windowed
    ones.
- [ ] **Mount cost.** Mounting 1,000 rows under 5 ms; per-row memory under
  4 KB (earlier measured around 24 KB before sharing).
- [x] **Performance budget in CI.** A callgrind gate on filter, mark,
  insert_top, remove, mount and one-frame edits, failing on a regression
  over 5% (`tools/bench_gate.sh`, with the engine's workloads and the
  gallery module's size). Check: the gate fails on a deliberate slowdown.
- [ ] **Windowed operations stay under 1 ms** at 5,000 rows (done; held by
  the gate).
- [ ] **Frame cost of the gallery pages.** Every action in the screenshot
  tour (task #63) repaints only what changed: no full repaint except theme
  and transform changes, no layout flash outside what moved. Check: the
  tour's `flashStats` per step, written down; anything extra fixed.
- [x] **One layout per flush.** A mid-flush layout (the round hook, or a
  rule pulling layout) waits while elements just made wait for their first
  styles or words (craft_planes `fence` / `fresh_fenced` over the style
  and text families and template sites):
  before, an element just mounted was laid out without its style first,
  and its neighbours moved away and back (Design's eye toggle relaid out
  every layer row). Check: the Design probe shows one layout per action.
- [ ] **Transforms per subtree, not per window.** Any stored transform
  switches the whole window out of framed paint, and the first transform
  coming (or the last going) repaints everything. Make frames per
  transformed subtree. Meanwhile components place by layout, not
  `translate` (Slider and Switch thumbs moved off transforms). Check: a
  test toggling a translated element repaints only it.
- [ ] **Startup.** Time from wasm load to first frame measured and under
  100 ms for the gallery.

## 3. Correctness (9 → 10)

- [x] **Gallery under the frame checker in the normal suite.** Every page
  visited and driven with the checker on: the page tests run with
  `check_frames`, `overlaps_on_every_page` and the fuzz test visit all
  nine pages, and none is `#[ignore]`d, so `cargo test` in `gallery/`
  runs them (CI runs them with the CI item below).
- [x] **Gallery fuzz test.** Random inputs through the testing API on every
  page, the frame checker on, compositing on and off, a fixed seed in CI
  and a long run on demand (`gallery/tests/fuzz.rs`; `FUZZ_SEED`,
  `FUZZ_STEPS`; seeds that found bugs are pinned).
- [x] **Compositor proofs.** Layer enter, leave, sleep and wake keep the
  canvas equal to a full repaint. Check: a Verus theorem, or a checked
  model, plus the checker on composited gallery runs. Done: `between`
  verified in place (`src/layer_change.rs`); `layer_change_repaint`,
  `sleep_then_wake_is_full_repaint`, `composite_is_flat_at` and
  `incremental_composite` (`proofs/repaint.rs`); the composite
  premise checked on every composited gallery fuzz frame
  (`check_composite`). COMPOSITOR.md §12. Whole pipeline:
  `engine_is_ideal` (`proofs/pipeline.rs`, 459 verified in the root):
  from input events through the reactive graph, hit testing, style,
  layout, repainting and compositing, craft's run equals re-evaluating,
  hit-testing and painting everything from scratch, at every event and
  every pixel, under stage premises that are checked at runtime rather
  than proven for style (craft_scene), layout (craft_flat) and effect
  layers. COMPOSITOR.md §13 says which, stage by stage.
- [x] **Update flashes cover every repaint.** A test that every frame that
  damages pixels records a flash (the native probe from this session,
  made a test over the gallery). Done: with flashes on, the frame checker
  also checks that every canvas pixel a frame changes lies under a flash
  it recorded (`check_flashes`), under the gallery fuzz's random input
  (`update_flashes_cover_every_change`). It found flashes at bounds, not
  ink (shadows, focus rings, paths), none for scrolls, and none where a
  moved element was.
- [x] **No leftover debug.** No `eprintln`, no `DBG` markers, no ignored
  tests without a reason. Check: `tests/no_leftover_debug.rs` greps the
  sources (prints only where listed) and every `#[ignore]` says why; it
  runs in the normal suite, so in CI once there is one (§6).

## 4. Maintainability (5 → 10)

- [x] **Split `graph/frame.rs` (4,806 lines)** into stage modules: moves,
  recompute, occlusion, emit, layers, flashes. Each under about 800 lines,
  its invariants written at its top. Done 2026-12-13: `frame.rs` (254
  lines, with a stage table) and `frame/` (segment, compute, geometry,
  place, recompute, flashes, emit, occlusion, moves, index, check).
- [x] **Split `graph.rs` (4,085 lines)**: window state, element data, tree
  edits, ids and lookups, focus, a11y. Done 2026-12-13: `graph.rs` keeps
  the window's state; `graph/` adds window, commands, tree, node, styles,
  rules, states, content, scroll, passes, queries, hit, switches, census.
- [x] **Split `graph/compositor.rs` (1,364 lines)** into choice and
  bookkeeping. Done 2026-12-13: `compositor/choose.rs`,
  `compositor/bookkeeping.rs`, `compositor/frames.rs`.
- [x] **Remove the compiler dumps** (`view.long-type-*.txt`) from the repo
  root, and ignore them in `.gitignore`. Done 2026-12-13.
- [x] **One current architecture document.** `ARCHITECTURE.md` describes
  the engine end to end, a section per subsystem, with an index of the
  current documents; superseded designs are in `docs/history/` with a note
  at the top of each saying what became of it; designs not yet built are in
  `ui/docs/design/`. Done 2026-12-13.
- [x] **Contributor guide.** How to build, the three suite modes, the frame
  checker, how to add a test, how to read a failing frame. Done
  2026-12-13: `CONTRIBUTING.md`.

## 5. API and developer experience (6 → 10)

- [x] **One element type.** Any element takes any style helper, and lists
  and components are elements too (`KeyedVirtualList` gets `flex_1`).
  `.item(.., |it| ..)` becomes ordinary styling on the child. *Done
  2026-12-14:* every kit component is `Styled`, and so is `View` itself: a
  view's style goes to the elements it puts in its parent (a component's
  root, each row of a list or template, whichever branch shows), over
  their own (`tests/view_styles.rs`, `tests/component_styles.rs`).
  `Element::item` is gone. `Element` stays the builder of what only an
  element has (children, handlers, an id); a view is what composes.
- [x] **Complete style helpers, generated from one table.** Margins
  (`m_*`, `mt`, `mx`, …), padding, sizing, gaps, corners and borders: 47
  families, 2,031 helpers, written into `style/tailwind.rs` from the
  table in `tests/style_table.rs` (`STYLE_TABLE_WRITE=1` rewrites them).
  Its tests call every helper against its core call (`p_4` is
  `padding(Sides::ALL, space(4.0))`) and check the regions are current;
  margins, insets and the rest are on every `Styled` type, gaps on every
  container. Colors are the core's `bg`/`text_color`/`border_color` with
  theme tokens, not per-shade helpers.
- [x] **A supported way to write fixed text** in tests and prototypes
  without `#![allow(deprecated)]`: `Text::untranslated("..")`, which the
  identity check (`Harness::untranslated_texts`) still reports on a
  shipped screen.
- [x] **Errors that name the element.** A panic in an element's style,
  text or handler prints `craft_ui: in the style of the Box element
  #Page / Row(3) made at src/page.rs:40:9 with text "…"` as it unwinds
  (`src/blame.rs`; `made at` where sites are recorded, as in a harness),
  and craft_planes names the rule or effect it unwound through; a stop
  (an async read not yet answered) names nothing. A harness target that
  matches nothing says what is there: the element exists but is not laid
  out, or the ids, texts, or that role's names like it. `grid_rows` and
  `tw` warnings give the caller's line; a duplicate id names both
  elements. Still without the element: the two layout-time warnings (a
  grid area outside its template, `grid_lanes` on a subgrid), which run
  where the style is resolved, not where it was written.
  `tests/blame.rs`, `reactive/planes/tests/trace.rs`.
- [ ] **Built-in devtools.** One switch for an overlay with the update
  flashes (done: `flash_updates` scopes), an element inspector, the style
  layers, and a reactive graph view (who read what, what ran this frame).
- [ ] **Work through FRICTION.md and FEEDBACK.md.** Every open entry fixed
  or answered.
- [ ] **API reference complete.** Every public item documented, with an
  example for each builder; `cargo doc` without warnings. Done: every
  public item of craft_ui is documented (`#![warn(missing_docs)]` keeps
  it so; `#[open_enum]` now carries docs on a variant's named fields), a
  component's guide is on its type rather than its private module, and
  `cargo doc` is clean for craft_ui and craft_planes. Left: an example on
  each builder.
- [x] **Examples.** Counter, todo, form, data table and canvas editor in
  `examples/`, each under 100 lines. Each `main` drives its app as a user
  would and checks what it shows; `tests/examples.rs` runs them in the
  suite. Writing the todo found a kit bug: a control bound with
  `Binding::split` to a list row's item took its own write back as
  refused, because the row's item follows a step later; the check now
  waits until the write has settled.

## 6. Build and tooling (5 → 10)

- [x] **Stable toolchain.** `rust-toolchain.toml` pins stable 1.100.1 and
  no crate uses a nightly feature; the suites build and pass on it (CI
  runs them with the CI item below).
- [x] **The gallery builds without GPU for headless tests.**
  `cargo build --release --target wasm32-unknown-unknown` in `gallery/`
  builds a `no_std` module for the headless Canvas 2D harness. Float
  rounding goes through `libm`, as `f32::round` is `std`-only. For the
  interactive gallery, `gallery/build.sh` enables the `gpu` feature and
  the page requires WebGPU.
- [ ] **Wasm under 3 MB** (now 7.75 MB after `wasm-opt -Oz` with the GPU
  renderer and the component tests; 6.31 MB without the tests, the
  `component-tests` feature; the GPU renderer is 0.5 MB. It was 4.99 MB
  before the gallery carried craft_ui's component tests and the kit grew
  the Combobox, CodeEditor, Markdown and the P2–P5 options. `build.sh`
  prints the size and runs wasm-opt, warning when it is not installed).
  Where the code is now (before wasm-opt, from twiggy over a build with
  names): craft_ui 1.9 MB in 10,300 functions; `alloc` 1.0 MB in 8,200
  (Vec, BTreeMap and drop instantiations); craft_planes 0.9 MB, of which
  `Cx`'s generic methods are 0.5 MB in 3,000 copies and `Chunks` 0.27 MB
  in 780; the gallery 0.5 MB; fonts and shaping 0.8 MB. What would reach
  3 MB is fewer instantiations: `Cx` and `Chunks` methods that take their
  value type through a vtable rather than a type parameter, as rules
  already do, and maps keyed through one erased BTreeMap. Done:
  - craft_layout deleted: craft_flat is the only layout engine (1.3 MB
    after wasm-opt).
  - `compact` keeps no type names in craft_planes' columns (0.2 MB).
  - Rules share their column's code: a family's rules sit behind one
    vtable (`SlotRules`, `EffectRules`), so a column's code is its value
    type's, and a rule's own code is its call and its drop. `run_block`
    is one function for every column; making a cell, a handler, a
    window lend and a context swap keep their bookkeeping out of the
    per-closure copy. 0.9 MB, at 0.03–0.75% more instructions (perf
    probe: mount, repaint, hover, click, tab).
  - ICU4X data only for the locales the gallery ships (English):
    `gallery/icu_data/`, made by `gallery/icu_data.sh` with icu4x-datagen
    and read through `ICU4X_DATA_DIR` (the gallery's
    `.cargo/config.toml`), in place of every locale's. 0.67 MB.

  What is left is mostly code that is the app's own: rule and handler
  bodies, boxed-closure shims (the gallery's 1,585), and craft_ui (1.5 MB). Fonts and
  shaping code (skrifa, read-fonts, harfrust) is 0.8 MB.

  The data (1.3 MB before the ICU cut, from the link map): ICU4X locale
  data for date and time formatting, every locale's month and day names
  and patterns (about 0.3 MB, more among the unattributed constants: the
  cut saved 0.67 MB in all); the
  Inter font (0.12 MB); Unicode and shaping tables (0.1 MB); strings
  (0.09 MB); panic locations (0.08 MB); vtables (0.08 MB); the WGSL
  shader source (0.03 MB); about 0.4 MB of small constants not yet
  attributed.
- [ ] **Faster suites.** Share one build across the normal, check and audit
  modes; run check and audit on a sample per commit and in full nightly.
  Target: under 10 minutes per commit.
- [ ] **CI.** `.github/workflows/ci.yml` runs the engine, flat, space, syntax,
  diff, the UI's normal, check and audit modes, no_std, and the gallery with
  its wasm build, on every push to main and pull request. Left: size and
  bench gates, and the example crates.

## 7. Platform coverage (7 → 10)

- [ ] **Desktop renderer at parity** with web, tested with the same frame
  checks.
- [x] **Accessibility gate.** `gallery/tests/accessibility.rs`, on every
  page: each control a person acts on has a name, nothing takes focus
  without a control's role, Tab visits every stop in tree order, and that
  order reads top to bottom and left to right, a column at a time (a
  stop scrolled out of a list counts where the list ends; a move to
  another masonry lane may go up). It found unnamed sliders (`Slider`
  had no way to be named: `accessibility_label`), settings switches, the
  task list's checkboxes and the design canvas's shapes; all named now.
  Contrast has its own gate (`contrast.rs`).
- [ ] **Right-to-left and input methods** across the gallery pages, not
  only in unit tests.
- [ ] **Screenshot tour** through the testing API on every page (task #63),
  run in CI with images kept as artifacts.
