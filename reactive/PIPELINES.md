# Collection pipelines

How `craft_reactive` iterates collections incrementally, where it is going,
and how it will run in parallel. The chain API (`items.iter()`,
`items.sorted_iter(by)`, adapters, consumers) is DESIGN_LOG 59; this is
the plan for what is under it.

## 1. Requirements

1. **Compositional.** A chain is a source, stages and a sink. Any stage
   composes with any other, any sink ends any chain, and a collected chain
   is a source again. Adding a stage or a sink touches only its own code.
2. **Incremental.** A change to `d` entries costs `O(d)` stage runs and
   what the sink needs per change: `O(1)` for sums and counts, `O(1)` for
   `max`/`min` until the winner leaves, `O(log n)` for an order. Never a
   rescan the sink can avoid.
3. **Closures read the graph.** A stage closure may capture signals,
   derived cells, models and other collections from outside the chain and
   read them through the graph, tracked: a change to one re-runs exactly
   the entries that read it (user requirement, 2026-12-05). One closure
   per chain, attached to the chain's node, not one per entry.
4. **Parallel-ready, still `no_std` and wasm.** Work on disjoint entries
   or disjoint key ranges can run on separate workers, with disjointness
   proved by the borrow checker (`split_at_mut`), not by `unsafe`. The
   sequential executor stays the default, and the only one on wasm.
5. **Same answers as from scratch.** Every sink's result equals what a
   computation from scratch over the current entries gives (ties broken by
   key order). Debug builds check it.

## 2. Today (DESIGN_LOG 59)

- **Sources:** a `Keyed` or a `Projection`; each write pushes the changed
  slot to the collection's listeners (`Touch`).
- **Stages:** `map`, `filter` and `filter_map` compose into one closure
  `Fn(&Cx, &K, &V) -> Option<W>`. That closure runs in a `MapRule`, whose
  entries are graph nodes sharing it (`MapEntries`, slot in `Rule::slot`).
- **Sinks (step 2):** `SumSink`, `CountSink` and `BestSink` implement one
  `Sink` trait. A `Reduce` pipeline feeds a sink from its source directly;
  a `MapRule` whose output is `Reduced` feeds it from its entries. Both
  install through `Build::__install`. `collect` (the `MapRule` with a
  `Collected` output) and the sorted `Order` still have builder methods
  of their own until step 3.
- **Sorted:** `sorted_iter(by)` is a second chain type with copies of the
  adapters. Its order is kept in sorted blocks (§5).
- **Costs that should go:** a `project` feeding a chain checks every
  entry each time its rule runs.

## 3. Target: source, stages, sink

```
Source ──batch of deltas──▶ Stage ∘ Stage ∘ … ──batch of deltas──▶ Sink
(slot, key, old, new)        map, filter, sort_by                   reduce, order, collect
```

- **Delta.** `(slot, &K, old: Option<&W>, new: Option<&W>)`. A batch is
  the deltas since the sink last ran, in slot order.
- **Source.** A collection, or a collected chain. Already emits slots;
  the pipeline node turns them into deltas.
- **Stage.** A static type (`Map<F>`, `Filter<P>`, `FilterMap<F>`), with
  composition by type as `Iterator` adapters do: zero-cost. A stage maps
  one entry to `Option<W>`. Stages that read cells are tracked per entry
  (§4).
- **Pipeline node.** One graph node per chain. It owns:
  - the pending slots;
  - per slot, the last stage output (`Vec<Option<W>>`, by slot, so the
    sink sees old and new without a projection);
  - per slot, a graph node only if that entry's run read a cell.
- **Sink.** One trait for every consumer:

  ```rust
  trait Sink<K, W> {
      type State;
      type Out: PartialEq;
      fn apply(state: &mut Self::State, batch: &Deltas<K, W>);
      fn finish(state: &Self::State) -> Self::Out;
      /// Parallel half (§6): `None` if the sink cannot split.
      fn combine(a: Self::State, b: Self::State) -> Option<Self::State> { None }
  }
  ```

  The sinks are `Sum<G: Group>`, `Count`, `Best<MAX>`, `Collect` (a
  collection: a source again), `Order` and the sinks after an order.
- **Sorting is a stage.** `sort_by(by)` keeps an `Order` and turns entry
  deltas into position deltas. `first`, `last`, `nth`, `position`,
  `take(n)` and windows are sinks after it. `sorted_iter(by)` becomes
  `iter().sort_by(by)`: one chain type, adapters before and after
  sorting.
- **`Build` is ownership only:** `fn own<P: Pipeline>(&mut self, p: P) -> &'h P::Out`.
  Root or scope is the one thing a builder decides. Sinks never touch
  `Build`, `Scoped` or `Ui`.

## 3a. Properties carried down the chain

A chain's type carries properties that each method reads to choose its
behaviour (user direction, 2026-12-05). They are zero-sized type
parameters, so choosing costs nothing at run time and a wrong use is a
compile error.

| Property | Values | Set by |
|---|---|---|
| Order | `KeyOrder` (default), `SortedBy<B>`, `Unordered` | `iter()`, `.sort_by(b)`, `.unordered()` |
| Execution | `Sequential` (default), `Parallel` | `.parallel()`, `.sequential()` |

```rust
items.iter().parallel().filter(..).sort_by(|_, _, t| t.due).take(20).collect(cx); // parallel, sorted window
items.iter().unordered().map(..).collect(cx);       // a bag: dense, swap-back removal
items.iter().parallel().filter(..).sequential().max(cx);
```

**Stages pass properties through.** `map`, `filter` and `filter_map` keep
the order, `sort_by` replaces it, and `unordered` drops it. A future
re-keying stage (`group_by`) resets it to the new key's order.
`parallel`/`sequential` switch execution from that point on.

**Order decides what exists and how ties break.**

- `first`, `last`, `nth`, `position` and `take` exist only on a positional
  order (`KeyOrder`, `SortedBy`), through a `Positional` bound.
- Under key order, `max`/`min` break ties by key. Under `Unordered` any
  winner will do: no tie counting and no scan for the next tie.
- `collect` makes a keyed collection under key order and a sorted list
  under `SortedBy`. Under `Unordered` it makes a bag: a dense vector with
  swap-back removal, O(1) a change, contiguous to iterate and to split.
- Correctness: under a positional order a result equals one computed from
  scratch. Under `Unordered` it equals it as a set (ties and order may
  differ). Debug builds check accordingly.

**Execution decides how the work runs.**

- Under `Parallel`, stages split by slot range and the order by block
  range (§6). Closures must be `Send + Sync`, and cell reads use the
  two-phase log.
- A sink without `combine` is a compile error under `Parallel` until a
  `.sequential()` precedes it.
- On wasm without threads, `Parallel` runs the same chunked code on one
  worker.

**Selection.** Each sink is a trait with an implementation per (order,
execution) pair, for example `Max for (KeyOrder, Sequential)` is today's
best-with-ties engine. The compiler picks the engine, with no run-time
branch.

## 4. Closures that read the graph

A stage closure keeps today's signature, `|cx, key, value|`, and may read
any cell it captured: inputs, derived cells, model fields, other
collections. Reads are tracked per entry:

- An entry runs as a run of its own node (as `MapRule` entries do now),
  so a read records an edge from the cell to that entry. A change to the
  cell marks the entries that read it, and they re-run. Nothing else does.
- An entry that read nothing but its source entry needs no node: the
  source's delta already reaches it. The node is made the first time a
  run reads a cell (today every entry has one; making it lazy is step 4).
- The closure is the chain's, stored once in the pipeline node. An entry
  costs its slot's cached output and, if it reads cells, a node.

## 5. The sorted order: blocks

The order is a vector of sorted blocks of at most 128 items each, plus a
Fenwick tree over the blocks' sizes (`chain::Tree`).

- A change is a binary search over the blocks' last items, one inside a
  block, and a short move: contiguous memory, not a chain of dependent
  pointers. A full block splits in two; an emptied one goes.
- `nth` and `position` descend the Fenwick tree in `O(log blocks)`.
- A key range is a contiguous run of blocks, which is what §6 needs.

At 10,000 entries a change followed by `first` costs 363 ns (the
earlier treap cost 470); most of what is left is the pipeline layers
above the order, which §3 removes.

## 6. Parallel execution

Everything parallel happens inside one sink's `apply`, or in one
pipeline's stage runs, which already hold their state exclusively. The
graph's marking and notification stay on one thread.

- **Per-slot state splits by slot range.** Stage outputs, sum
  contributions and collected slots are vectors by slot. Sort the batch
  by slot, split it and the vectors with `split_at_mut` (or `chunks_mut`),
  and each worker owns a disjoint `&mut` range, borrow-checked. Each chunk
  produces a partial sink state, and `combine` merges them:
  - `Group` sums add;
  - `Best` takes the better, ties by key order;
  - `Collect` writes disjoint slots and needs no combine.
- **The order splits by key range.** Route each delta to its block
  (binary search), group by block, and `blocks.split_at_mut` gives each
  worker a contiguous run of blocks. Then, sequentially: split blocks that
  overflowed, drop empty ones, and rebuild the Fenwick tree (a prefix
  sum, itself parallel).
- **Stages that read cells, in two phases.**
  1. Workers run entries against a frozen read-only view of the graph.
     The view is valid because nothing is written during a refresh (S4).
     It reads only clean cells, appends each read to the worker's own log
     (entry, node, aspects), and requires `T: Sync` for a value read
     across threads.
  2. The pipeline commits the logs sequentially: the entries' edges, as a
     sequential run would have recorded them.

  An entry that meets a cell that is not clean (it would need a refresh,
  which writes the graph) stops, and runs again sequentially after the
  phase. Results equal the sequential run's; only the order of edge
  recording differs, and it is not observable.
- **Executors.** `iter()` runs on the sequential executor. `par_iter()`
  is the same pipeline on a parallel one, behind a `std`/`parallel`
  feature. No closure changes, only `Send + Sync` bounds on what crosses
  workers. On wasm without threads only the sequential executor exists.
- **Tested before threads exist.** A test executor splits every batch
  into random chunks, runs them one after another, and combines. It
  checks `combine` and the split code on every fuzz run, sequentially and
  under Miri.

## 7. Steps

| # | Step | Status |
|---|------|--------|
| 1 | Sorted blocks replace the treap (`chain::Tree`) | done 2026-12-05: 470 → 363 ns, change + `first` |
| 2 | Pipeline node and the `Sink` trait. `Sum`, `Count`, `Best` are sinks. A chain without stages reduces its source directly (`Reduce`); with stages, its entries run in the `MapRule` into a sink (`Reduced`), with no projection. `Build::__install` owns any pipeline | done 2026-12-05: `map(..).sum()` 171 → 99 ns a change; full `max` rescan 19.3 → 14.9 µs (slot-order sweep). Left for step 3: `collect` and the sorted consumers still use `__filter_map`, `__index`, `__derive`, `__project`; the property parameters (§3a) arrive with `sort_by` and `unordered` |
| 3 | `collect` and the order as installed pipelines (`Build` is `__install` only); the property parameters; `sort_by` as a stage setting `SortedBy`; `first`, `last`, `nth`, `position`, `take` as `Positional` sinks; `sorted_iter` becomes `iter().sort_by`; `unordered()` with the bag `collect` and tie-free `max`/`min` | |
| 4 | Lazy entry nodes: an entry gets a node only once its run reads a cell | |
| 5 | `combine` on sinks, and the chunked test executor in the fuzzers | |
| 6 | `par_iter()` on a parallel executor behind a feature: slot-range and block-range splits, two-phase reads | |
| 7 | A `project` feeding a chain checks only the entries its run changed | |
