# Performance plan: per-element cost and structural changes

Status, 2026-12-02: P6 and P5 (first part) are done (see *Results*); P1–P4 are planned.

> This plan and its measurements date from before the move to craft_planes,
> craft_scene and craft_flat; the numbers are history. Current performance
> goals and the budget are in `ROADMAP.md` §2; new measurements are recorded
> at the end of this file.

## The problem, measured

All measurements are callgrind instruction counts on `ui/tracker`, the
seven-screen issue tracker, in a release build. Wall times come from the same
build in `Harness`.

| Action | Instructions | Wall time | Elements |
|---|---|---|---|
| Open the issue list (240 rows) | 198.6M | ~27 ms | ~1,700 created |
| Open the board (240 cards) | 230M | ~23 ms | ~1,700 created |
| Move one card to the next column | 57.9M | ~4 ms | ~6 removed and created; 812 repainted |

Opening either screen costs more than a 60 fps frame. The cost is about 115k
instructions per element: ~66k mounting, ~14k layout and ~22k paint. The
inclusive costs come from the profile of opening the issue list:

| Area | Inclusive | What it is |
|---|---|---|
| `set_style` | 28.8M | resolve, compare and intern a 984-byte `Style`, then refresh params |
| `create_inner` | 26.9M | a node with default params, then a style |
| `layout_rules` | 19.8M | walks to the root into a fresh `Vec`; runs twice per element |
| `context_at` (paint) | 17.9M | walks to the root into two `Vec`s; replays inheritance and placement |
| `refresh_text` | 15.9M | shaping (the work itself) |
| `intern` | 10.4M | linear scan of 16 recent styles with deep `Style::eq` |
| `effect` creation | 10.9M | one reactive effect per text rule and per token-styled element |
| `dispose` | 8.3M | tearing down the previous screen's effects and nodes |
| `solve` | 23.1M | layout |
| `paint_frame` | 36.8M | of which `recompute_dirty` is 32.8M (`context_at` is part of it) |
| `memcpy` + `malloc` + `free` (exclusive) | ~36M | mostly `Style` values moved and boxed |

The card move is different: it's layout-bound. `solve` takes 33.7M, `paint_frame`
16.4M (of which `context_at` is 5.1M and segment rebuilds only 1.8M), and the
engine's ordering (`rank`) 2.6M. A one-card move is structurally a remove
plus an insert in two columns. The engine spends most of the frame on it,
and the cards below then repaint because their positions changed.

## Phases

The phases are ordered by gain over risk. Every phase is measured with the
same callgrind workloads before and after it is accepted (see *Measuring*).
A phase lands only if the standard workloads (`perfcmp`: list mount and
repaint, hover, click, Tab) don't regress.

### P1. No walks to the root (ui; ~35M of 199M on open, ~5M on move)

- `layout_rules(el)`:
  - Today it builds the whole ancestor chain and replays every scope's rules
    for every element, twice per element: once in `create_inner` and once in
    `refresh_params`.
  - Fix: keep each node's resolved `LayoutDefaults` on its `Node`. A child
    resolves from its parent's resolved rules plus its own edit, in O(1). A
    rules change already walks the subtree (`set_style`'s `rules_change`),
    so it refreshes the cached values there.
- `context_at(el)` in paint:
  - Today it computes each dirty element's `Inherited`, `Place` and layer
    from the root.
  - Fix: memoize per frame. `recompute_dirty` visits dirty elements in tree
    order with a small cache keyed by parent (an `El → (Inherited, Place,
    layer)` map filled on demand and cleared at the frame's end). Siblings
    then share their parent's context, and the walk stops at the nearest
    cached ancestor. No allocation per element.
- Check: the frame checker (`WebApp::check_frames`, a full repaint compared
  to the incremental frame) covers paint. Layout rules have tests in
  `tests/layout_*` and the `scope` tests.

### P2. A smaller, cheaper style record (ui; ~25–35M)

- Intern by hash:
  - Today `Styles::intern` deep-compares against up to 16 recent entries.
  - Fix: hash the style once (`Style: Hash` over its fields, with floats by
    bits) into a `HashMap<u64, Vec<Weak<Style>>>`. Equal styles share one
    `Rc` app-wide, and later comparisons become pointer comparisons
    (`Rc::ptr_eq`) in `set_style` and `diff`.
- Build it once:
  - Today mount resolves into a `Style` by value and moves it through
    `create_styled → set_style → intern`, which accounts for most of the 13M
    `memcpy`.
  - Fix: resolve straight into an interned `Rc<Style>` and pass the `Rc`.
- Hot and rare parts, as `Element` was split:
  - Today `Style` is 984 bytes.
  - Fix: keep the fields most elements set inline (box, colours, text basics)
    and move rare ones (transforms, shadows, gap rules, grid placement, text
    rarities, conditions' extras) behind shared `Rc` parts. Target under 300
    bytes. Equality then compares the inline part and part pointers.
- Check: a size guard test like `tests/element_size.rs`. Paint and layout
  suites, and the golden corpus.

### P3. Themes without an effect per element (ui; ~15–20M, and memory)

- Today:
  - A token-styled element resolves tokens to `Rgba` when its style is built.
  - It also gets a reactive effect that tracks the theme, so it can rebuild
    its style on a theme change.
  - That is one engine node, closures and a disposal per element. Most kit
    elements use tokens.
- Fix:
  - Keep tokens unresolved in `Style` (a `Color` stays `Color::Token`).
  - Resolve where colours are used: paint, plus contrast and focus-ring
    code.
  - A theme change becomes "repaint everything", which it effectively is
    already.
  - Only elements with reactive styles or conditions keep their effect.
- Text that reads cells keeps its effect (that is real dependency
  tracking). Static text (`label`) already has none.
- Check: the theme tests (`tests/theme*`, `tests/colors.rs`, the
  `styling_api` token test), `subtree_theme` (`with_theme`) and a GPU parity
  run.

### P4. Structural edits in the layout engine (engine; ~25M of the 34M move)

- Investigate first. Split the move's 33.7M `solve` into:
  - the cost of removing and inserting a 6-node subtree;
  - re-ranking (`rank`, the scheduler's order);
  - the positional reflow of the siblings that shift.
- Expected fixes:
  - Insert and remove without re-planning the frame. The hybrid ordered
    frames have a certified static visit sequence, so splice the subtree's
    sub-sequence into it instead of re-certifying the frame (see
    `memory/hybrid-ordered-frames.md`).
  - Shift siblings whose sizes are unchanged without re-evaluating their
    producers: only their position changes, which is one placement producer
    each.
- Check: Verus `proofs/view.rs` and `robust_order.rs` in both
  configurations, the golden corpus (`tests/golden`), the structural fuzzers
  (smoke first, then fuzz, separately), and the Chrome benchmark.

### P5. Moved elements keep their paint (ui) — first part done

- Done: a pure move skips the unit-by-unit comparison.
  - An element whose segment has the same size at a new origin damages its
    old and new `drawn` rectangles directly (`frame::damage_change`).
  - Every unit's footprint lies inside its segment's `drawn`, so this
    covers what `diff_damage` would find.
  - Test: `tests/repaint.rs` `moved_rows_repaint_exactly`, a spacer changing
    height above 30 rows at scales 1, 1.5 and 2.25, with quarter-pixel
    shifts. Each frame is checked against a full repaint. Without the move
    damage, the test fails.
- Not done: translating the cached segment instead of rebuilding it.
  - `check_frame` requires a cached segment to equal a fresh one bit for
    bit. Segments hold absolute layout coordinates, and float addition is
    not associative: `(y + offset) + delta` can differ from
    `(y + delta) + offset` in the last bit, most of all at large `y`.
  - So a translated segment is not always the fresh one.
  - What it needs: segments kept relative to the element's origin, with the
    origin applied when the scene is built (and in footprints, damage and
    `check`). Then a move changes one origin and nothing else.
  - The rebuild is about a third of a shifted row's paint cost
    (`compute_segment`, 3.4M of 11.5M for 1,000 rows); `context_at` is
    another 1.6M (P1).
- Later, compositor work (`COMPOSITOR.md`): the GPU work for shifted pixels
  goes away only when the shifted content is a layer.

### P6. Lists stay linear (ui and reactive engine) — done

- Row region (`rx/regions.rs`):
  - A new row's top elements are found by walking back from the anchor
    (`Graph::prev_sibling`), O(row), not O(list).
  - An update touches only rows whose item changed (each row keeps its
    last item and position).
  - Reordering moves only the rows outside the longest run already in order
    (`in_order`, patience sorting). Before, any move re-inserted every
    row, and each re-insert invalidated it.
  - Test: `tests/lists.rs` `rows_follow_random_reorders_inserts_and_removals`
    (300 random steps).
- Change log in the reactive engine:
  - `Cx::changed_since(collection, since) -> (Option<Vec<K>>, u64)` lists
    the keys changed since a count. It covers collections and projections,
    and each key appears once however often it changed.
  - The log is kept per collection once someone asks: one entry per slot.
    Nothing is registered, so a disposed reader leaves nothing behind.
  - Test: `reactive/planes/tests/deltas.rs` `a_projection_from_deltas_matches_one_from_scratch`.
- Selections (`rx/lists.rs`): a sorted index (`Order`) is updated per
  changed pick, with no re-sort. `first(n)` takes `n` from the index.
- Shared stores (`rx/shared.rs`):
  - A view catches up from a log by change count, not by scanning every
    key.
  - A window's writes are found through `changed_since`, not by diffing the
    whole view.
- Left (other phases):
  - Appending a row to a 10,000-row column costs about 97M. 86M of that is
    the layout engine replanning the column (P4).
  - A computed `each` still builds its whole item list per update. That is
    inherent to a closure that returns the list; `each_of` over a collection
    is the per-change form.

## Results

Instructions per operation (callgrind, `ui/tests/perf_probe.rs`, list
scenarios over `CG_ROWS` rows):

| Operation | Rows | Before | After P6 | After P5 |
|---|---|---|---|---|
| Move one row near the front (`rows_of:edit`) | 1,000 | 14.7M | 2.5M | |
| | 10,000 | 142.0M | 17.7M | |
| Shared store write (`rows_shared:write`) | 1,000 | 15.1M | 2.4M | |
| | 10,000 | 147.0M | 16.9M | |
| Shift every row (`rows_of:front`) | 1,000 | | 21.0M | 11.5M |
| | 10,000 | | 211.2M | 103.8M |
| Append one row (`rows_each:add`) | 10,000 | 108.8M | 96.4M | |
| Tracker: move one board card | | 57.9M | | 54.1M |
| Tracker: open the issue list | | 198.6M | | 196.6M |

Mounting stays linear: 77M for 1,000 rows, 771M for 10,000. The standard
workloads did not regress: full repaint of 10,000 rows is 247.5M (−3.8%),
and mounting 2,000 buttons is 486.8M (+0.6% against the build before P6,
which is within the noise between builds).

## Threads: 1 against 4 (decided 2026-12-13)

`bench_compare`, 5,000 rows, release, 4 cores, two runs each
(`CRAFT_THREADS=1` and `=4`, alternated), ms:

| Operation | 1 thread | 4 threads |
|---|---:|---:|
| mount | 351–369 | 294–349 |
| edit_text | 0.24–0.25 | 0.21–0.26 |
| select | 0.12–0.14 | 0.11–0.13 |
| mark_10pct | 16.9–19.6 | 17.3–20.3 |
| insert_top | 0.59–0.70 | 0.57–0.75 |
| remove | 1.8–2.2 | 1.5–2.3 |
| filter | 73–83 | 66–75 |
| resize | 25.8–29.4 | 24.5–29.5 |
| unmount | 25.0–28.2 | 23.5–29.2 |
| scroll | 0.58–0.67 | 0.44–0.72 |
| hover | 0.47–0.50 | 0.34–0.59 |

**Decision: no 3× target; the pool stays on the two passes that use it.**
Only style resolution (`craft_scene::par_map`) and the layout solve
(`flat_split`, the subtree split of `OWNERSHIP.md` §10.3) run on the
pool. They gain where they have the work: mount −6 to −16%, filter
−10%. Everything else is within this machine's run-to-run noise (±10%),
because those operations are small edits whose time is sequential work
(the scene glue's `add`/`apply`, craft_ui's build and paint), not a wide
level. 3× at 4 threads on every operation would need that sequential
work split, which is an O(changed) walk per edit: there is not enough of
it per operation to pay for a fork. So A6 (parallel paint and store
passes) is not pursued; `CRAFT_THREADS` defaults to one thread per core,
wasm runs on one, and the pool does nothing below `2 × LEAST` items, so a
small edit never forks.

### Where the threads go: stages (2026-12-13, later)

The decision above is being revisited: the goal is now every operation
scaling with threads. `BC_STAGES=1` prints each operation's wall time
per stage (`craft_ui::debug::set_stages`, spans in the pipeline, the
scene's pass, craft_flat's solve and paint). `BC_MEM=0` turns off the
benchmark's allocation counting. That counting is two atomic writes per
allocation, which every thread meets on one cache line, so it understated
threads in every earlier run.

The 5,000-row mount, one thread (ms), and what runs on the pool:

| Stage | ms | On the pool |
|---|---:|---|
| Build: component rules, element creation | ~150 | no: rules run in `Local` mode (`Rc`, thread-locals) |
| `flat.solve_changes` (25 incremental solves) | ~120 | its wide levels only; the bookkeeping around them is sequential |
| `flat.apply` (scene to craft_flat glue) | ~65 | no |
| `flat.publish` (rectangles out) | ~44 | no |
| `scene.shape` (text shaping) | ~50 | yes, now (below) |
| `scene.style` | ~35 | yes (`par_map`) |

Layout runs 17–25 times during one mount: the inbox's rows have
layout-dependent conditions (`Track::Conditions`) and a row measurer,
so the root's round hook lays out every round of the build's flush.

**Text shaping is batched and parallel.** `refresh_text_with` queues the
element. `Graph::flush_texts` shapes the queue before anything reads a
block: at the start of the scene's pass, after `take_resolved`, and
before paint. The paragraphs the cache lacks are shaped together on the
pool (`TextSystem::prepare`), each pool thread with its own harfrust
`ShaperData`: shaping writes the data's atomic lookup caches, which
threads sharing one contend on. Measured with
`cargo run --release --example shape_scale`, 20,000 sentences take
165 ms on 1 thread and 62 ms on 4 (2.7×). Batching also made one thread
faster: mount 368–408 ms (430–500 before), mark_10pct 63–72 (75–90).

Whole operations still do not speed up with 4 threads (three alternating
runs, `BC_MEM=0`): mount 360–384 ms against 368–408, filter 104–109
against 99–104, mark_10pct 61–63 against 63–72. About 70% of each is
the rules and craft_flat's sequential bookkeeping. What scaling them
needs:

1. Layout once per flush, not once per round, for readers that can wait
   for the frame's layout phase. An experiment that skipped the round
   hook's layout cut mount by 20%. Fewer, larger solves are also what the
   level split parallelizes.
2. craft_flat's bookkeeping on the pool: `apply`'s declarations are pure
   per element, `publish` writes disjoint slots, and the passes' seed
   walk and commit run per slot.
3. The build on the pool: component rules in craft_planes' `Shared` mode
   (its block-parallel settle), which needs `Send + Sync` rules and the
   window state out of thread-locals. This is the only path to
   near-linear mount and filter, and it changes the component API.

### Layout once per flush; where the solve's time goes (2026-12-13, later)

**Step 1 is done.** The round hook now waits while anything else is
pending in the round (`Cx::round_pending`) and while views are being
mounted. A flush lays out when it has nothing left but the layout.
Past 32 rounds a flush is feeding back through the layout and lays out
each round again (`Cx::round_number`), so a loop that never settles
still ends each frame the same way. Mount now does 9 layouts instead of
17–25, and mount, mark_10pct and filter are 10–15% faster. The 9 that
remain are inherent: a long list measures its rows a batch (n/8) at a
time, reusing row slots, and each row is laid out once (75k slots for
5,000 rows of about 15 elements).

**Step 2, measured.** `BC_STAGES=1` now also prints craft_flat's phases
(`engine::timing`):

- `flat.propagate`, `flat.pass`, and the wall time of the split sections
  (`flat.up_par`, `flat.down_par`);
- the CPU time the workers spend in them (`flat.up_work`,
  `flat.down_work`);
- the solve's other parts: `flat.olds`, `flat.keep`, `flat.followers`,
  `flat.solve_all`;
- `flat.split_misses`.

Mount of 5,000 rows, 4 threads (ms):

| Part | ms | Notes |
|---|---:|---|
| `flat.pass` | ~62 | split sections ~30 wall; ~32 sequential around them |
| split sections, workers' CPU | ~72 | ~2.5× over wall; no misses |
| `flat.olds` + `keep` + `followers` + `solve_all` | ~33 | sequential |
| `flat.apply` | ~53 | sequential; `facts` is only ~5 of it |
| `flat.publish` | ~31 | sequential walk with run shifts |
| `shape.apply`, `take_resolved`, `scene.style` | ~30 each | sequential parts around the pool work |
| rules (build) | ~140 | `Local` mode |

The split sections cost about twice the instructions' worth of time on
one thread, yet callgrind finds the same instruction count (936M against
903M) and the same cache misses with and without the split. Running the
split's runs on the calling thread costs as much as on the pool. The
loss is therefore in this VM, not in the code: in-pool arithmetic alone
reaches 3.2× at 4 threads here. Finer runs gain about 10%. What keeps
whole operations from scaling is the sequential share: about 200 ms of
bookkeeping around the parallel sections, plus the rules. Each piece of
bookkeeping is 10–50 ms and needs its own split: the per-slot size reads
of `olds` and `keep` with a memo per chunk, the publish walk by subtree,
and the declarations ahead of `apply`. Even all of them together leave
mount bound by the rules (step 3).

### Step 2 tried: the solve's bookkeeping on the pool (2026-12-14)

Measured first, on the same 4-vCPU VM (idle, no CPU quota), 5,000-row
inbox, `BC_MEM=0`:

- **More threads are slower everywhere, including stages that never
  touch the pool.** Mount 354 ms at 1 thread, 403 at 4. Filter 113
  against 131. `flat.apply` 40 against 46. `scene.lay_out` 167 against
  176. 2 and 3 threads are as slow as 4, so it is not
  oversubscription.
- **Idle workers don't burn the time.** At 4 threads the process uses
  only about 1 s more CPU than at 1 thread over a 6 s run. Runs of the
  same build vary by ±15% (mount 345 to 415 ms at 1 thread), so compare
  per-stage times, not totals.
- **The machine can scale this kind of work.** A standalone rayon
  microbenchmark gathers through a random index over 32 MB 3.5× faster
  at 4 threads (60 to 17 ms), and over a 128 KB table 3× faster at 3
  threads. But one fork and join costs 20 µs at 1 to 2 threads and
  60 µs at 4.

Then `olds` and `keep` were split: each piece of slots read on the pool
with its own memo.

- **No gain.** `olds` stayed at about 4.5 ms per mount. `keep` went
  from 8.4 to 12 to 15 ms. It still got no faster with runs of at least
  2,048 slots and no more runs than threads, so fork cost is not what
  limits it.
- **`keep` was already slower at 4 threads before it was split**
  (9.4 against 8.5 ms, all on one thread). It reads the tables the
  split sections of the pass have just written on other cores. Moving
  those lines back across cores is what the sequential parts pay at
  4 threads, and splitting more of the bookkeeping adds more of that
  traffic. The change was reverted.

**What this means for step 2 as planned:** splitting each 5–50 ms piece
of bookkeeping (`olds`, `keep`, `apply`'s declarations, `publish`)
separately does not pay here. What could pay:

- Parallelism by ownership rather than by phase: one thread takes a
  subtree through every phase (apply, solve, publish), so its data stays
  in one core's cache. This is how `settle`'s threads keep their blocks.
- Fewer, larger forks.
- Step 3, the rules (about 140 ms of a mount), which is the largest
  sequential share.

Whether any of this reaches near-linear speedup must be measured on
bare-metal cores. On this VM a fork costs 60 µs, and cache traffic
between cores costs more than the split saves.

### Prototype: threads that stay, each subtree on its own thread (2026-12-14)

`craft_flat::Owned` is a split on threads made once that stay running.
The calling thread is one of them. Between calls the others spin for
50 µs, then park. Run `k` of a call always goes to thread `k % threads`,
so a pass that cuts its fork level into the same runs each time gives
each thread the same subtrees. A call is a store and an atomic count: a
barrier between running threads costs 0.5–1.2 µs here, against 25–72 µs
for a rayon fork and join. Turn it on with `CRAFT_FLAT_OWNED=1` (the
scene's `flat_split`).

Mount of 5,000 rows (ms):

| | `flat.pass` | split sections, wall | workers' CPU in them |
|---|---:|---:|---:|
| 1 thread | 57–61 | (not split) | |
| 4, rayon | 57–58 | 29–31 | 66–68 |
| 2, owned | 60–65 | 36–39 | 58–64 |
| 3, owned | 55–59 | 30–33 | 62–67 |
| 4, owned | 48–54 | 23–28 | 63–70 |

- **The pass gains 10–20% at 4 threads.** Removing the fork and join
  saves about 5 ms of wall time per mount in the split sections. The
  operations as a whole stay within run-to-run noise.
- **Each slot costs about 1.8× more on a worker.** The split sections'
  work is about 33 ms on one thread, judged from the pass less its
  sequential part. Spread over threads it takes 60–70 ms of CPU, and
  that holds at 2, 3 and 4 threads alike, so it is not contention
  between the threads. Callgrind counts the same instructions.
- **The cause is where the data was last written.** The main thread
  writes every slot's inputs just before the pass: `apply`'s
  declarations and the pass's seed walk. It reads the outputs right
  after (`keep`, `publish`). A worker therefore always starts from lines
  held in another core's cache.

So ownership helps only if it covers every phase that touches a subtree:
a thread takes its subtrees through `apply`, the pass, `keep` and
`publish`, and the main thread does only the levels above the fork.
That is the next step. On its own, the solve-level split can't do
better than this.

### Owned subtrees (2026-12-14, later)

What was built:

- **A stable owner per slot.** `Split::owner` deals slots out in blocks
  of 256 across the threads, so a row's slots, made together, mostly
  share one block. Where a split `owns` its work (`Owned`), both
  directions of a pass cut their fork level by owner (`runs_of`): one
  run a thread, the same slots on the same thread every pass and every
  solve.
- **Level order inside each run.** Up the tree, a run takes its slots
  deepest level first across all its subtrees, not one subtree after
  another. Down the tree, it walks breadth first. Before this, the split
  path cost about 40% more per slot even on a single core. Callgrind's
  cache model shows no more misses (2.0M L1 data misses on both paths)
  and only 4% more instructions. The likely cause is branch prediction:
  a level of a list is the same template element row after row, so in
  level order consecutive slots take the same branches.
- **`Members::put` writes with a load and a store**, not a locked swap:
  only the run that owns a slot writes it.
- **`olds` reads each slot on its owner** (`Tree::owned_map`).

Mount of 5,000 rows (ms):

| | `flat.pass` | `flat.olds` | mount |
|---|---:|---:|---:|
| 1 thread | 55–62 | 4.3–4.5 | 332–372 |
| 4 threads, rayon | 49–50 | 4.1–4.3 | 346–352 |
| 4 threads, owned | 44–45 | 3.4–4.2 | 325–356 |

What paid off and what didn't:

- **The pass is 20–25% faster at 4 threads.** Workers' CPU in the split
  sections fell from about 63 to 57 ms against about 30 ms of the same
  work on one thread.
- **What remains is the cold start.** All split runs on the calling
  thread take about 43 ms; on 4 cores, 57 ms. The main thread still
  writes every slot's inputs (`apply`) and reads the outputs
  (`publish`).
- **`keep` on owners was slower** (7.9 to 10.5 ms): its cost is the
  bitset flips and writes, not the per-slot reads. It was reverted.
- **Not moved:**
  - `apply`'s declarations read each element's content (not
    `Sync`) and fill the glue's spec cache, which is the same API
    change as step 3.
  - `publish` is a depth-first walk with shared run shifts and an
    ancestor stack; splitting it below the list's rows is the next piece
    of work if this continues.

Whole operations stay within run-to-run noise. Layout's sequential
parts (`apply` about 38 ms, `publish` about 26, `keep` about 9) and the
rules (about 140 ms) are the rest of a mount. Even all of craft_flat at
4× would save about 90 ms of 330. `Owned` stays opt-in
(`CRAFT_FLAT_OWNED=1`).

## Measuring

- **Workloads:**
  - `ui/tracker/tests/perf_open.rs` (ignored test: `OPEN=issues|board`,
    `MOVE=1`).
  - `ui/tests/perf_probe.rs` (ignored test `cg`): the standard workloads
    (`CG_SCEN=hover|click|tab|list|...`) and the list scenarios
    (`rows_each|rows_of|rows_shared` with `:edit|:front|:add|:write`,
    `CG_ROWS`).
- **Callgrind:** compare instruction counts against a baseline built from a
  copied tree, never `git stash` (`memory/baseline-builds.md`, `memory/callgrind-for-regressions.md`).
- **Wall clock:** the wasm bench (`wasm-bench/bench.mjs`) for whole-frame
  changes. Wall-clock noise between builds is about 4%, so instruction
  counts decide.

| Workload | Now | Target after P1–P3 | Target after P4–P5 |
|---|---|---|---|
| Open the issue list | 198.6M | ≤ 130M | ≤ 120M |
| Open the board | 230M | ≤ 150M | ≤ 140M |
| Move one card | 57.9M | ~50M | ≤ 15M |
| Full repaint, 10,000 rows (`perfcmp`) | 260M | ≤ 240M | ≤ 240M |

The targets are estimates from the inclusive costs above. Each phase records
its actual numbers in this file.

## Resizing retained views

A change of placement can preserve both intrinsic measurements and paint.
The layout engine still reports the element whose position changed. Ordinary
alignment and overlay insets can reuse lengths. Contour-dependent alignment,
content edits, and parent-relative dimensions still participate in the solve.
On an unchanged tree, the scene walk can skip an unchanged branch even when
the solve began at the root. A translation must preserve the device pixel
grid to carry a whole subtree.

The paint diff considers clipping separately from changes to the contents.
For an axis-aligned, stationary, whole-pixel rectangular clip, only the
symmetric difference of the two clips changes visibility. The segment diff
still accounts for simultaneous content edits. On a renderer sensitive to
antialiasing at cut edges, the inner edge of a shrinking clip participates
in damage widening. Rounded and fractional changes keep the conservative
region path. See [the compositor design](COMPOSITOR.md) for layer lifetime
and scroll prefetch behavior.

The browser host can opt into `craft_a11y_patch(reset)`. It shares retained
state and reset semantics with `craft_a11y_update`. For nodes whose only
change is their box, the optional `geometry` array contains successive
groups of five numbers, `[id, x, y, width, height]`, in parent content
coordinates. Semantic changes still send the full node. The browser applies
the patches in the same frame and leaves unchanged DOM fields alone.
Stable parent and sibling order lets Rust reuse the previous tree links.
A structural change rebuilds those links. Rust still walks the semantic
tree so that changes to focus, names and relationships are observable
during a resize.

The regression tests are in `flat/tests/placement.rs`,
`ui/scene/tests/resize_scale.rs`, `ui/tests/retained_resize.rs`,
`ui/tests/a11y_patch.rs` and `ui/gallery/a11y_patch_check.mjs`.

## Checking browser startup and headless rendering

The interactive gallery and demos require WebGPU. The browser host
reports an attachment error on the page and stops. Test tools load
`web/craft-headless.js` through a separate fixture. Selecting manual
scheduling, changing a URL or running without a GPU cannot switch an
interactive page to Canvas 2D.

Build the gallery, install Playwright and pngjs, then run the following
from `ui/gallery` with Chromium installed. `renderer_check.mjs` exercises
the interactive entry point with controlled WebGPU bindings. The other
commands run the headless Canvas 2D reference renderer.

```sh
node renderer_check.mjs
node composite_check.mjs
node canvas_worker_check.mjs
node bench_canvas_worker.mjs www/craft_ui_gallery.js worker-results
REVERSE=1 node bench_canvas_worker.mjs www/craft_ui_gallery.js worker-results-reversed
```

The benchmark exercises a real sidebar drag with the compositor enabled.
It compares the main thread and a dedicated worker, each with the browser
defaults and with `alpha: false, desynchronized: true, willReadFrequently: false`.
Only the visible canvas gets the hints. Opaque output requires a view that
paints its entire background. Check the returned context attributes and
the browser's GPU status separately.

The worker owns the transferred canvas, WASM state and retained surfaces.
It calls the same `createCanvasRenderer` as the headless DOM fixture. Versioned image
uploads become ImageBitmaps in the worker. The worker transfers only the
accessibility patch back to the page. The benchmark waits for each reply
so incremental frames remain ordered and input cannot build up in a queue.
It drives pointer samples directly. The normal browser host still manages
keyboard input, IME, focus, files and other browser integrations.

The JSON records individual frames plus p50, p95 and p99 in milliseconds.
`main` measures synchronous dispatch and patch application on the page.
`service` measures the engine through drawing commands and patch creation.
`elapsed` includes the round trip through the end of the DOM update.
`interval` measures the time between input samples scheduled on animation
frames. The measurements exclude screenshot comparisons. None measures
when the pixels reached the display. Use browser tracing on the target
hardware to assess compositor latency and actual presentation.

## Draggable row mounts

Run the native release benchmark from `ui` with
`CRAFT_THREADS=1 cargo run --release --example bench_component_mount -- 9 --drag`.
Each pair has the same document titles, keyed model, filter and text bindings.
The only builder added to the draggable version is `.drag_data(...)`.
Mount ends at `WebApp::measured` returning. The first frame column includes
the mount and encoding the first frame. A separate run counts successful
allocation requests through that frame, including reallocations at their new
size. Window destruction is outside both measurements.

These medians come from 16 alternating rounds on one pinned Linux CPU,
with five warmups and nine samples per case per round (144 samples).
The baseline created a separate mount for each draggable row. The new
version shares a template, binds the gesture to the pressed row, and creates
the preview when the drag starts.

| List | Mount, µs | Through first frame, µs | Requests | Requested bytes |
| --- | ---: | ---: | ---: | ---: |
| 32 plain | 229.6 → 214.4 | 296.0 → 279.7 | 1,576 → 1,576 | 452,623 → 452,103 |
| 32 draggable | 364.4 → 232.2 | 448.5 → 285.1 | 2,829 → 1,594 | 686,693 → 453,959 |
| 512 plain | 2,062.4 → 2,073.7 | 2,323.7 → 2,324.5 | 12,577 → 12,577 | 3,393,289 → 3,385,089 |
| 512 draggable | 3,948.3 → 2,134.8 | 4,331.0 → 2,382.3 | 31,566 → 12,595 | 6,939,879 → 3,386,945 |
| 10,000 virtualized, plain | 2,254.6 → 2,308.6 | 2,339.2 → 2,390.6 | 16,335 → 16,335 | 4,017,938 → 4,017,450 |
| 10,000 virtualized, draggable | 2,389.8 → 2,298.2 | 2,485.9 → 2,389.9 | 17,492 → 16,347 | 4,193,266 → 4,018,354 |

At 32 and 512 rows, enabling drag now adds 18 requests and 1,856 requested
bytes per list. The virtualized list already limits mounting to a 20-row
viewport plus overscan. Its setup still creates 10,000 model entries and
filter results, and drag adds 12 requests and 904 bytes. Timing varied
between runs, particularly in the tails. The small difference in virtualized
mount times is inconclusive. These results measure startup costs only.
Pointer capture, cancellation, source removal and slot reuse have separate
interaction tests in `tests/template_rows.rs` and `tests/virtual_rows.rs`.
