# Parallel layout and styling

> **Historical.** Plan of 2026-12-05 for parallel layout in craft_layout. craft_ui now lays out with craft_flat; whether its pool stays is open (`ui/ROADMAP.md` §1).

Layout in craft is already a dependency graph: the batch scheduler captures one vertex per sizing slot and one edge per input the verified request dispatcher lists (`sizing_requests::request_inputs`), orders the vertices topologically (Pearce–Kelly, `robust_order`), and evaluates them in that order. Styling in craft_ui is per element. Both are graphs whose independent parts can run at the same time. This document is the plan for doing so, and its running record.

## 1. What there is to run in parallel

`cargo bench --bench real_workloads -- --graph` prints each workload's first scheduled solve as a graph (`LayoutTree::dependency_profile`):

| Workload | Nodes | Slots | Edges | Critical path | Slots / path |
| --- | ---: | ---: | ---: | ---: | ---: |
| browser/article_reflow | 97 | 507 | 669 | 12 | 42 |
| browser/product_catalog | 521 | 1,942 | 1,652 | 12 | 162 |
| compositor/tiled_split_resize | 218 | 741 | 618 | 14 | 53 |
| compositor/floating_drag_and_raise | 162 | 520 | 392 | 9 | 58 |
| cad/docked_viewport | 132 | 532 | 520 | 16 | 33 |
| cad/assembly_inspector | 266 | 1,064 | 884 | 9 | 118 |

The graphs are shallow and wide: the critical path grows with tree depth (9 to 16 slots), the slot count with the node count. A wavefront schedule (each level the slots whose inputs the levels before computed) has 33 to 160 slots per level on these trees, and far more on large ones. The same command builds large documents (a column of rows, each a wrapping label, a fixed label and an icon) and times their cold first solve and a full re-solve over the retained graph:

| Rows | Nodes | Slots | Critical path | Slots / path | Cold solve | Full re-solve |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 4,001 | 16,007 | 10 | 1,601 | 3.3 ms | 0.76 ms |
| 5,000 | 20,001 | 80,007 | 10 | 8,001 | 17 ms | 3.7 ms |
| 20,000 | 80,001 | 320,007 | 10 | 32,001 | 60 ms | 14.6 ms |

Two findings set the order of the work:

- **Most of a cold solve is building the graph, not evaluating it:** about three quarters (capture, rows, the topological order). Capture is local per node (a slot's edges are its dispatcher inputs), so it parallelizes as well as evaluation does; and for a freshly captured graph, depth levels are a topological order, which can replace the incremental Pearce–Kelly ordering on that path.
- **Evaluation is a quarter, and its levels are thousands wide** on large trees: the wavefront has room for every core.

The work is fine-grained. On the same workloads (`--frames 30`, `--cold`):

| | Time |
| --- | --- |
| A warm incremental frame | 4–30 µs |
| A full solve | 30–90 µs |
| A cold first solve | 80–300 µs |

Waking a sleeping thread costs about 5–20 µs, and each level of a wavefront costs a synchronization. So:

- **Incremental frames stay sequential.** They touch tens of slots; there is nothing to gain.
- **Parallelism is for large work:** a cold solve or a large invalidation of a tree in the thousands of nodes, where a level holds hundreds of slots and the solve takes milliseconds. A cost estimate (slots, measured text) picks the schedule per solve.
- **Grain is a chunk, never a slot.** Each task takes a contiguous run of a level, of at least a few hundred slots.

## 2. Why it is correct

The scheduler's soundness already rests on locality, proved for every slot of every layout (`sizing_finish::finish_locality`): a slot's value depends only on its data, on the state its parent's producers wrote for it, and on the values of the inputs the dispatcher lists. Two consequences carry over to parallel evaluation unchanged:

1. **Any topological order gives the same values.** A slot reads only inputs that precede it; their values do not depend on the order either (induction over the order). Evaluating a level in any order, or at once, is one more topological order.
2. **Determinism.** The values are a function of the inputs, so a parallel solve is bit-identical to a sequential one, on every run and every thread count. The golden suites compare exact bits and keep doing so.

What a proof must add is the absence of interference: concurrent slots write disjoint state and read nothing a concurrent slot writes. Section 3 is the discipline that makes that true; section 5 is how it is checked.

## 3. Architecture

### 3.1 Levels

The depth of a vertex is one more than the deepest vertex it reads (`dependency_profile` computes it in one pass over the execution order). Sorting the execution order by depth is still a topological order, and it groups each level contiguously. The captured graph is static across warm frames, so levels are computed at capture and kept with the execution order.

### 3.2 Evaluation without shared mutable state

Today a slot evaluates through one `Host` holding `&mut` to the records, the frame data and the measurement source. Evaluation splits into:

- **A read view** (`&`): parameters, links, and the published words of earlier levels.
- **Each slot's own output:** its value, and the side effects it has today, returned instead of written:
  - the line words a wrap's Flow stamps on its children (`wrap_effects`);
  - warnings;
  - memo entries (lane memos, grid track divisions, text width cache).
- **A commit after each chunk** writes the values and merges the effects. A node's slots write distinct words of its record; a wrap's line words belong to its children, which no other producer writes.

The verified finishers already read through an access trait (`FinishAccess`) and return the value, so most of the split is in the host glue, not in verified code.

### 3.3 Measurement

The host's measurement callback is `FnMut` today. A parallel solve needs `Fn + Sync` (text shaping is the costliest work in a solve and the most worth spreading), with per-worker caches merged after the solve. The API keeps `FnMut` for the sequential path; the parallel path asks for the stronger bound.

### 3.4 Executor

craft_layout stays `no_std`. It defines the one operation it needs:

```rust
pub trait Workers {
    /// Run `task(i)` for each `i` in `0..count`, in any order, returning when all are done.
    fn for_each(&self, count: usize, task: &(dyn Fn(usize) + Sync));
}
```

`Sequential` is the default and the only implementation in `no_std`. A `parallel` feature adds one over `std::thread::scope` (a persistent pool to keep wakeups off the critical path). On wasm, threads need shared memory (`SharedArrayBuffer`, cross-origin isolation): a later target, with the same trait.

### 3.5 Placement

Placement is a top-down walk: a node's rectangle needs only its parent's frame. Sibling subtrees are independent, so large subtrees go to tasks (work stealing over subtree roots above a size threshold); rectangles are per node and disjoint. The incremental marks (`PlacementWork`) partition the same way.

### 3.6 Styling and the UI pipeline

craft_ui resolves an element's style from its own refinements, plus a small inherited set from its parent (`STYLING.md` §2): independent per element once its parent is resolved, so the same wavefront applies by tree depth. Two things stand in the way:

- **Shared ownership is `Rc`.** Interned styles are `Rc<Style>`; a parallel resolve needs `Arc` or an arena of styles indexed by id. The arena is better for memory too.
- **The reactive graph (`craft_reactive`) is single-threaded.** Rules run on the UI thread. Parallel styling applies to the resolution of already-computed refinements, not to running rules.

Text shaping and paint tiling are the other candidates, and likely the larger ones: shaping is independent per text run, and the tiler's passes per tile.

## 4. Phases

| # | Phase | Outcome |
| --- | --- | --- |
| P0 | Measure the graphs | `dependency_profile`, `--graph` (done) |
| P1 | Levels | execution order sorted by depth at capture; proof that depth order is topological; level ranges kept; no behavior change |
| P1b | Parallel capture | a fresh capture's per-node edge rows built in chunks and concatenated; its order from depth levels (Kahn) instead of Pearce–Kelly; the cold solve's larger part |
| P2 | Read view and slot outputs | host split into a read view and per-slot outputs (§3.2); a commit step; still sequential, bit-identical |
| P3 | `Workers` and a threaded solve | the trait, a `parallel` feature, a cost threshold; parallel cold and large solves; a benchmark of large trees (10k–100k nodes) to set the threshold |
| P4 | Parallel measurement | `Fn + Sync` measurement, per-worker caches, text measured in parallel |
| P5 | Parallel placement | subtree tasks |
| P6 | Styling | interned styles in an arena; resolution by depth level; then shaping and tiling |
| P7 | wasm threads | the `Workers` implementation on shared memory |

## 4a. Refactors first

An evaluation of the codebase (2026-12-04) found the attribute-grammar core sound and the layering around it costly: one grammar has four evaluators (the depth-first full solve, the batch scheduler, the ordered plan, the warm program) and about 8,300 lines of fast paths, each of which must be taught by hand to decline every new field (5 to 14 files per feature; a forgotten gate is silent). A parallel evaluator would be a fifth. So these refactors come before P2–P7, in order:

| # | Refactor | Outcome |
| --- | --- | --- |
| R1 | Opt-in specializations | `LayoutParams::extensions()`: every field classified by an exhaustive destructuring (a new field does not compile until it is), the rare ones as bits by the phase they affect; each fast path states the bits it handles; anything unclaimed is declined. |
| R2 | Pure slot evaluation | a slot reads an immutable view of its declared inputs and returns its value and effects; a commit writes them (P2). Locality by construction. |
| R3 | Interned parameter parts | `LayoutParams` stored as its five interned parts (rules, measure, layout, item, node), items typed by their parent (`LAYOUT.md` §2.3); the flat item fields move into items; tracks out of line. |
| R4 | One evaluator | the level/rank schedule over the captured graph evaluates every frame, sequential or parallel; the ordered plan and the warm program become precomputed schedules of it; the depth-first solve stays as a test oracle and for grid cycles where benchmarks require it. |
| R4b | Graph kernel (evaluation scope) | see below. |
| R5 | Arrangements own reads and equations | `LAYOUT.md` §2.2 finished: each arrangement states its reads and its equations together; dependency rows are derived from them. |

### R2. Pure slot evaluation: design

**What a slot's evaluation writes today** (the batch frame's `compute`, the finishers' access traits `FinishAccess`, `FlowAccess`, `IntrinsicRows`, and `Solve`):

| Write | Where | Whose state |
| --- | --- | --- |
| The value (`publish`) and its phase (`set_state` unsolved, then solved) | every slot | the slot's own word |
| Warnings (`warn`, `warn_cycle`, `warn_both_axes_ratio`) | finishers | the frame's list |
| Measurement (`text_width`, `text_min_width`, `text_height`, `reflow_width`, `window_extent`) and its caches | intrinsic, ratio, wrap producers | the host's caches; the callback is `FnMut` |
| Line marks and line words (`mark_line`, `wrap_effects`, `reset_wrap_output`, `finish_wrap_output`) | a wrap's Flow and Share | its children's records |
| Grid cells and tracks (`assign_width_grid`, `assign_grid_cells`, `resolve_content_tracks`, `track_content`) | a grid's Final | its children's cells, its own tracks |
| Fill scratch (`take_fill_spill`, `return_fill_spill`) | shares | a reused buffer, no state |
| Chain memos (`note_chained_final`, `lane_memos`) | chained Finals | the pass's memo, read by the next sibling |
| Placement marks (`mark_final_output`, `mark_sized_output`) | after a slot | the node's placement work |
| Cycle cuts (`cycle_cut::inject`, `restore`) | around a back edge's reader | the producer's word, temporarily |

**The target.** A slot evaluates against a `View` (`&`: parameters, links, published words) and writes into its own `SlotOutput`: its value, its warnings, its line writes, its grid writes, its chain memo, its placement marks. Measurement is a service (`&self`) whose caches are its own business: one per worker later, a `RefCell` now. A cycle cut becomes a view override: the reader's view answers the producer's provisional value; nothing is written. The commit applies an output: the value and phase to the slot's word, line and grid writes to the children's records (each child has one parent, so one writer), marks, warnings and memos to the frame. A slot that reads what it wrote in the same evaluation (a wrap's scan reads the line words it stamped) reads through its output first: the access object is the view plus the output, writes going to the output.

**Why it stays verified.** The finishers keep their traits; what changes is the host implementing them (glue, verified where it is today). Their postconditions already describe writes as effects on a model state (`flow::LineWrite`, `wrap_effects`, the `after`/`before` states of `measure_share`); the commit is proved to apply them to the words the sequential path wrote.

**Increments** (each sequential, bit-identical, committed on its own):

- R2a. Placement marks and warnings returned as effects; the commit applies them after the slot. Done: `SlotOutput`, `Host::begin_slot`/`mark_slot`/`commit_slot`, in batch evaluation (full and sweep) and the ordered evaluator; frame-level marks (edits, the grid memo) and warnings outside a slot go straight through. The chain memo (`lane_memos`) is a cache, not an output (a debug assertion checks it against recomputing, and chained items are ordered by their dependencies): it goes with measurement caches. Instructions unchanged (callgrind ±0.05%).
- R2b. Isolated evaluation (revised plan, 2026-12-04). The verified access traits stay as they are: a slot's measurement log (`measurement_requests`) is per-slot ghost state, so an access object that is a shared view plus the slot's own output can keep `&mut self`. What must not change during a slot is the shared state. Done: in isolated evaluation (`LayoutTree::set_isolated_evaluation`, hidden) a slot writes a working copy of each record it changes, reads through it, and its commit merges the changed phase bits and words back (`Overlay::commit`), so two slots of one node that write different parts of its record both land. Cycle cuts work unchanged: their injected values are restored before the commit, so they never land. Checked bit for bit: `real_workloads --isolated` (every workload, both evaluators, 40 frames) and `conformance --isolated` (5,062, unchanged). Direct evaluation keeps writing in place. Cost in direct evaluation: up to +1.7% instructions on product_catalog, +0.3–0.5% on the others (the overlay branch in the record accessors and the per-slot commit), accepted. The overlay's lookup is linear (a container's producer touched 48 records in one slot); it needs a map before the parallel path uses it.
- R2c. Frame data during a slot. Done: the grid content tracks are a slot output: the finisher reads the published list and keeps the tracks it resolved (`SizingFinisher::written`, read first by `find_tracks`), applied when the slot finishes (`commit_tracks`); `resolved_subgrid_window` takes a lookup. Classified, no change needed: the scratch buffers (`fills_scratch`, `occupied_scratch`) are taken and returned within a slot (per worker in P3); the chain memo is a cache; the window and pixel scale are read only; the depth-first solve's stacks and counters (`sizing_stack`, `prepare_stack`, `current_level`, `n_nodes_solved`, `has_cycle`) belong to the full search, not to scheduled slots. Left for R2e: `sizing_warned`, a monotone flag a slot's warning sets (read by the grid and viewport memos after the slot), merged by OR at commit. Checked: `real_workloads --isolated`, `conformance --isolated` unchanged.
- R2d. Measurement on shared reference. Done: `SlotMeasure` (`batch/slot_host.rs`), the four measurements an isolated slot asks for, on `&self`. Sequentially it is `SourceMeasure`, the frame's source and row text-width cache behind cells, so the measurements and their order are those of direct evaluation. P3 gives each worker a `Sync` one (the source's own measurement made `&self`, or measured ahead per P2).
- R2e. A slot evaluates against shared state. Done: isolated evaluation runs every slot on its own `SlotHost`, which holds the links, parameters, records and chain links by shared reference and writes only what it owns: working copies of the records it changes (`Overlay`), its mark and warnings (`SlotOutput`), and its frame data (a worker `LayoutData`: scratch, memo caches, the grid tracks of the pass, the warned flag). After the slot, `slot_host::isolated` merges the overlay's changed words and bits into the records, ORs the warned flag, and hands the mark and warnings to the frame host's `commit_slot`; the grid tracks are published at the end of the pass (`Host::end_isolated`). Slot evaluation is one generic function over `SlotEval` (the frame's direct sizes, records and outputs beside the solver's tree interface) in both evaluators (`evaluate_slot`; ordered `compute`), and the direct sizes are free functions over it (`batch::direct`), so direct and isolated evaluation share the code. The back-edge injection stays on the frame host around the slot. Not isolated: the warm sweep (disabled in isolated evaluation) and the prepare fast paths, which P3 schedules as whole programs. Checked: `real_workloads --isolated` (all workloads, both evaluators, 40 frames), `conformance --isolated` in release and debug (5,062), suites; callgrind on the direct path about 1% fewer instructions than before.

### R3. Interned parameter parts: design

**Measured (2026-12-05).** An interned `LayoutParams` is 1,112 bytes (the params table's docs said 160). The tracks are most of it: `children_layout` 288 (a grid's column template inline), `grid_rows` 264, `implicit_tracks` 64. The sizes, bounds and margins are 32 each; the item's fields 150 in all. Its fields are read in about 3,700 places across the engine, the proofs, ui, css and the tests, and built in 800 literals.

**The target.** A node's parameters are its five parts, each owned by one party (`incremental::Parts`, `LAYOUT.md` §2.5):

| Part | Type | Fields |
| --- | --- | --- |
| rules | `BoxRules` (the typed model's, plus `scrolls`) | `size`, `min`, `max`, `rule`, `padding`, `scrolls` |
| measure | `Measure` (the typed model's) | `text`, `image`, `custom` |
| layout | `ChildrenParams` | `arrangement` (`ChildrenLayout`), `grid_rows`, `subgrid_rows`, `implicit_tracks`, `track_align`, `origin_flipped`, `containment`, `contour_spacing`, `clearance` |
| item | `ItemParams`, then typed by the parent (`Item`) | placement: `position`, `anchor`, `margin`, `fill_weight`, `grid_span`, `grid_start`, `free_placement`, `free_margins`, `offset`, `auto_margins`, `safe`, `static_position`, `window_overflow` |
| node | `NodeParams` | `disabled`, `turned`, `transform`, `outline` |

The params table interns each part in its own table, and a node holds five ids. The solver reads a view: one reference per part, so a read is `params.rules.size` whether it is built or stored. Nodes built alike share every part. Leaves share one layout part (which holds the tracks), so the tracks are out of line where they are not used. A changed part is found by comparing ids, without comparing fields. The typed model lowers part by part, and rules and measure need no lowering. Typed items (`LAYOUT.md` §2.3) make a field the parent does not read unrepresentable in the stored form, as it already is in the typed API.

**Increments** (each sequential, bit-identical, committed on its own):
- R3a. Nested parts (done 2026-12-05: about 4,000 reads and literals across the engine, the proofs, ui, css, tests and benchmarks moved by a compiler-driven script; `BoxRules` and `Measure` are the typed model's; `SameInput` per part, `Parts::differing` compares parts; root 2,412 verified in both configurations; suites, conformance 5,062, golden corpus and workload hashes unchanged). `LayoutParams` becomes `{ rules, measure, layout, item, node }`, with the renames above. Every read and literal migrates, by a compiler-driven script: each read takes its part's path, and each literal groups its fields by part. Exhaustive patterns (`extensions`, `Parts::differing`, `same_input`, the Kani oracle) name the parts. `safe_arrange` is the parent's: it moves to the layout part, with its edits seeded as a layout change.
- R3b. Per-part interning and the read view. `ParamsColumn` holds five ids per row; `Kernel::node_layout_params` returns the view; `Parts::differing` compares ids where both sides are stored.
- R3c. Typed items. The item part becomes `Item` (`Root`, `Sequence`, `Grid`, `Overlay`); reads of a field only one kind holds go through the kind (a `Sequence` item's weight). The flat item fields leave `LayoutParams`; the conformance translator and the corpus build items by their parent.
- R3d. The documentation (`LAYOUT.md` §2.5, the params table's docs) and the memory figures.

### R4b. A shared graph kernel: evaluation scope

**Question:** should craft_reactive's core run on the same verified graph machinery as layout?

**Scope:**

1. **Extract, cleanly, in the layout engine.** Out of R4's evaluator, a `craft_graph` crate (`no_std`, building on stable, on craft_reactive's pinned nightly, and under Verus): adjacency storage, the Pearce–Kelly and robust orders (`batch_order`, `robust_order`), the rank sweep (`dirty_sweep`), levels and `Workers`, with their proofs. Layout is its first client and keeps no copy: the batch scheduler calls the kernel through the existing `Adjacency`, `Scheduled`, `Plan` and `SweepStep` traits. The extraction is a refactor of layout in its own right, held to layout's gates (proofs, golden suites, conformance, benchmarks).
2. **Prototype craft_reactive on it, outside the shipping engine.** Observed cells (effects and what they read) are swept in rank order by the kernel; unobserved derived cells keep today's lazy colored pull (Incremental's observer/necessity split). Edges recorded by each run feed the kernel's order as insertions and deletions.
3. **Prove what is new.** A sweep whose edges change while it runs (a rule newly reading a cell ranked after it): every dirty or notified vertex is still visited once, readers after producers. The current sweep theorem assumes fixed edges.
4. **Measure against craft_reactive's own bar.** `reactive/examples/bench.rs` (a rule re-run about 37 ns; no allocation in steady state; the read path's measured inline fast paths), its fuzz suites and Miri, run three times plus callgrind against a copied-tree baseline.

**Decision rule:** craft_reactive switches to the kernel only if the prototype matches its speed and keeps every behavior its fuzz suites check. Otherwise it adopts only the kernel's levels and `Workers`, to run the pure rules over large collections (`filter_map`, `fold`) in parallel, and keeps its own propagation. Either way, the outcome and its numbers are recorded here.

**What does not move:** craft_reactive's model (lazy reads, effects, async holds, scopes, collections) and its API. Layout does not run on craft_reactive: its dependencies are static and proved per slot, its cycles are intentional, and its cost per attribute is a packed word (see the evaluation record of 2026-12-04).

## 5. Verification

- **P1:** depth strictly increases along every edge, so the sorted order is topological; the existing sweep theorem then holds for it.
- **P2:** the read view and commit are verified glue: a slot's evaluation reads only the view, and the commit writes its outputs to the words the sequential path wrote.
- **P3:** interference freedom. A chunk's writes are disjoint from every other chunk's in the level, and from every read in the level, which holds because each slot writes only its own words and its children's line words, and every reader of those words is in a later level. This is a statement about the level partition and the write sets, provable on the model without modeling threads.
- **Always:** golden suites run both schedules and compare bits; a test runs every workload with 1, 2 and 8 workers.

## 6. Record

- 2026-12-04: R1 done. `LayoutParams::extensions()` classifies every field by an exhaustive destructuring (core, or one of 16 bits by the phase it affects); `src/specializations.rs` lists what each fast path claims, and every gate checks its claim (verified paths keep their own checks beside it; unverified batch paths dropped theirs, and `arrangement::greedy` is gone). The batch frame keeps each interned record's extensions (`ParamsColumn::extensions`). Claims reproduce today's tolerance, so behavior is unchanged (conformance 5,062, suites, golden); any new bit is declined everywhere. Cost: +0.2–0.8% instructions on the real workloads (callgrind, 20 frames), from computing each record's bits once when interned. `proofs/view.rs` 2,407 verified, 0 errors, both configurations.
- 2026-12-04: refactors R1–R5 and the R4b evaluation scope set before P2 (§4a). Layout stays off craft_reactive; craft_reactive may move onto the shared kernel if a prototype matches its speed.
- 2026-12-04: P0. `LayoutTree::dependency_profile` and `real_workloads --graph` (with large documents); the measurements in §1.
