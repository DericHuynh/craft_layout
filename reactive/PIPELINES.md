# Collection pipelines

Start a maintained chain with `items.incremental_iter()` and change its order
with `.sort_by_key(by)`. Use `cx.iter(items)` to read current entries with
a Rust iterator. Design log entry 59 describes the original chain API.
This plan covers the implementation and parallel execution.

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
- **Sinks (steps 2–3):** `SumSink`, `CountSink`, `BestSink` and
  `OrderSink` (with a pick: `First`, `Last`, `Nth`, `Position`, `Window`)
  implement one `Sink` trait over items `(order key, item)`. A `Reduce`
  pipeline feeds a sink from its source directly; a `MapRule` feeds one
  from its entries (`Reduced`), or writes a keyed collection
  (`Collected`, which owns it) or a bag (`Bagged`). All install through
  `Build::__install`, the builder's one method.
- **Order (step 3):** a chain's type carries `KeyOrder`, `SortedBy<S>` or
  `Unordered` (§3a); `sort_by` is a stage. The order is kept in sorted
  blocks (§5).
- **Lazy entries (step 4):** entries feeding a sink or a bag get a node
  only when their run reads a cell, and hear of source changes from slot
  notices, so a `project` feeding such a chain costs what its run changed.
  A `collect` over a `project` still checks every entry each time the
  projection's rule runs.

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
  `incremental_iter().sort_by_key(by)`: one chain type, adapters before and after
  sorting.
- **`Build` is ownership only:** `fn own<P: Pipeline>(&mut self, p: P) -> &'h P::Out`.
  Root or scope is the one thing a builder decides. Sinks never touch
  `Build`, `Scoped` or `Ui`.

## 3c. A trait, as `Iterator` is

A chain is any type implementing `Chain<'h, 's, 'env>` (2026-12-05, user
request): the source `Iter` and the adapters `Map`, `Filter`,
`FilterMap`, `SortBy`, `NoOrder` (and `&C`), with consumers as the
trait's methods. So reusable code works as with std iterators:

- **Return a chain**: `fn open(tasks) -> impl Chain<'h, 's, 'env, Key = u32,
  Item = Task, Order = KeyOrder> + Clone`, finished by each caller.
- **Return a consumer's cell**, for a root or a scope alike: `fn open_hours<C:
  Build<'h, 's, 'env>>(cx: &mut C, ..) -> &'h Derived<'s, u32>`.
- **Extend**: a user trait with a blanket impl over `Chain` adds adapters, as
  itertools extends `Iterator`. The trait carries no lifetime bounds in its
  header, so an extension needs none either.
- **Reuse in a component**: a list or grid takes `&T` or `T` where
  `T: Chain + Clone` and builds several consumers from clones (a count, a
  total, a sorted page). A chain is a description (a source handle and its
  closures), so cloning it is cheap. Each consumer is incremental on its
  own: a changed entry runs once in each.

The entry protocol is two hidden methods: `__visit` lends an entry's item
(the source lends its own value, no clone), and `__take` gives it owned:
lent and cloned by default, handed over by the stages that make items
(`map`, `filter_map`), so stages never copy what they made. Consumers that
keep items require `Item: Clone`. Chained adapters still cost what fused
code does: 1,240.06 instructions a change either way.

`sum` requires only std traits, through `Summable`, implemented for
every type with `Sum` (the empty sum, as `Iterator::sum`), `+=` and `-=`
by reference, `Clone` and `PartialEq`: all std numbers, and any user type
implementing those. Integers give the sum from scratch, overflow behaving
as std arithmetic does (a panic in debug builds); floats may differ in the
last bits, as adding and taking out rounds.

## 3d. Std's `Iterator`, incrementally

Each method behaves as std's does on the items in the chain's order (key
order by default), checked by `tests/std_methods.rs` against std over the
same items. Ties follow std: `max*` keep the last of equal items, `min*`
the first. Costs are per changed entry; bench at 10,000 entries.

| Std | Here | Per change | Bench |
|---|---|---|---|
| `map`, `filter`, `filter_map`, `inspect` | adapters; may read cells | one entry run | |
| `sort_by_key` | `sort_by_key(key)`; key may read cells | O(log n) | |
| `sort_by` | `sort_by(compare)`: a total order, no cells | O(log n) | 110 ns + `first` |
| `rev`, `skip`, `take` | on ordered chains; compose (`rev().skip(1).take(2)`) | O(log n) | 195 ns `rev().take(5)` |
| `next`, `last`, `nth` | `first`, `last`, `nth` | O(log n) | |
| `count`, `sum` | | O(1) | 93 ns `map + sum` |
| `product`, `fold`, `reduce` | segment tree; `op` associative and commutative (as rayon's `reduce`) | O(log n) | 105 ns |
| `any`, `all` | counts | O(1) | 114 ns |
| `find`, `find_map` | the first match in order | O(log n) | |
| `position` | `position(p)`: two orders kept | O(log n) | 138 ns |
| | `position_of(key)`: where a key's item is | O(log n) | |
| `max`, `min` | | O(1) until the winner leaves | |
| `max_by_key`, `min_by_key`, `max_by`, `min_by` | the key or comparator sees only items; floats via `total_cmp` | O(1) until the winner leaves | 92 ns |
| `partition`, `unzip` | two collections | as `collect` | |
| `collect` | keyed (key order) or bag (unordered) | O(1) / O(log n) | |

Not provided, and why:

- `enumerate`, `step_by`, positional `zip`: an insertion shifts every later
  position, so a change is O(n). Use `position_of`, a window
  (`skip(n).take(m)`), or a join by key (future).
- `chain`, `flat_map`, `flatten`: one-to-many entries or merged key spaces
  (future).
- `scan`, and a `fold` whose `op` depends on order: sequential state; a
  sorted window and a derived cell instead.
- `peekable`, `fuse`, `cycle`, `by_ref`, `try_*`: consuming a stream; a
  chain is a description, never consumed.

## 3a. Properties carried down the chain

A chain's type carries properties that each method reads to choose its
behaviour (user direction, 2026-12-05). They are zero-sized type
parameters, so choosing costs nothing at run time and a wrong use is a
compile error.

| Property | Values | Set by |
|---|---|---|
| Order | `KeyOrder` (default), `SortedBy<B>`, `Unordered` | `incremental_iter()`, `.sort_by_key(b)`, `.sort_by(cmp)`, `.unordered()` |
| Execution | `Sequential` (default), `Parallel` | `.parallel()`, `.sequential()` |

```rust
items.incremental_iter().parallel().filter(..).sort_by_key(|_, _, t| t.due).take(20).collect(cx); // parallel, sorted window
items.incremental_iter().unordered().map(..).collect(cx);       // a bag: dense, swap-back removal
items.incremental_iter().parallel().filter(..).sequential().max(cx);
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

## 3b. Zero cost

A chain costs what a hand-written incremental pipeline would (checked
2026-12-05):

- **Stages compose statically.** Adapters are closures in the chain's type
  and compose into one; `map`, `filter`, `map` into `sum` runs exactly as
  many instructions per change as the same work fused by hand into one
  `filter_map` (1,240.06 each, by callgrind; `bench`, "zero cost").
- **Properties are types.** Order, and how ties break (`ByKey`, `BySlot`),
  are type parameters resolved when compiling; no comparison asks at run
  time which kind it is.
- **Absence costs a bit, as `Option` would like to.** A sink's per-slot
  cache (`Items`) keeps values unpadded and presence as a bitset: `None`
  costs one bit (an `Option<u64>` is 16 bytes, the store 8 bytes and a bit),
  and zero-sized items (a count's) cost only their bit. The API is std's:
  `max`, `min`, `first`, `last`, `nth` are `None` when nothing is there,
  `position` when the key is not, `sum` of nothing is zero, `count` 0;
  `filter_map` drops an item by returning `None`.
- **No checks the invariants make redundant.** A sink's view indexes the
  source's slots without a bounds check in release builds (slots never
  go); debug builds check.

What is inherent and stays: per slot the last item (a sink needs the old
value to take it out), one indirect call per pipeline run (as every graph
node runs), and the order's copy of each key. Testing a slot's presence
reads a second array (the bitset): a scan that tests slots one by one in
key order (`max`'s seek to the next tie) is about 11% slower than with
`Option` in place; sweeps over present slots are not.

## 3e. Batches and SIMD

A batch that touches at least a quarter of a consumer's slots (and 64 or
more: a transaction rewriting a list, a pipeline built over existing
entries) updates the per-slot items, then rebuilds the sink from them
(`Sink::rebuild`) instead of feeding it each change. The rebuilds are
written for the compiler to vectorize at the SSE2 baseline (no
`target-cpu`, no intrinsics): the item store hands each fully present
64-slot word over as a plain slice (`Items::words`), and the loops over
it have no branches or early exits.

- `sum`, `count`, `any`/`all`: one sweep (`paddq` and the like: 65 of the
  153 instructions of `SumSink<u64>::rebuild` are packed).
- `max`/`min`: two sweeps, a branch-free select for the best value (a
  vector max or min for numbers: 278 packed in the `u32` pipeline, 165 in
  the `u64` one), then a compare per item for ties, keys compared only
  between ties.
- The order and `position(p)`: one sort, cut into blocks (a batch of all
  100,000 entries, then `first`: 291 → 100 ns an entry).
- `fold`/`reduce`/`product`: leaves refilled, combined bottom-up once
  (O(n), not O(n log n)); a tree, not vectorized.

The order's searches (sorted blocks) halve to a window of 8 items, then
count the items before the one sought with a compare and add each, no
branch (`count_before`): vectorized for small plain items (32 packed
instructions in each `(u32, u32)` search), binary throughout for items
that own memory. Blocks keep items and slots apart, and every block's last
item sits in one contiguous `fences` array, so finding the block no longer
touches each block's own allocation. Counting a whole block and all fences
was tried first and was slower (284 → 552 ns, change + `first` at 10,000):
at SSE2 width a lexicographic pair compare costs about 10 operations per 4
items, more than the branches it saves. With the window, change + `first`
at 200,000 entries 610 → 442 ns, `position_of` 650 → 488 ns, at 10,000
284 → 257 ns.

For `sum`, `max`, `count` and `any` a full batch costs about 57–61 ns an
entry either way: about 730 instructions an entry, mostly the write path
(the key's B-tree lookup, about 30%; marking the collection's `changes`
cell's readers again on each write, about 20%), not the sink.

## 3f. The algebra: folds out of the free monoid

Every consumer is a fold: for a monoid `(M, ·, e)` and a map `f` from
items to `M`, the one homomorphism `h` with `h([x]) = f(x)` and
`h(xs ++ ys) = h(xs) · h(ys)`. The stages before a consumer give `f`
(`map`, `filter` are themselves homomorphisms between free monoids, which
is why they compose at no cost); the consumer gives `M`. An ordered chain
folds a sequence (the free monoid), an unordered one a bag (the free
commutative monoid, hence swap-back removal), and changes live in the
free abelian group on the items (an entry leaving is minus its item).
Incremental means `h(after) = h(before) · h(change)`, and what `M` allows
decides what is kept (`src/measured.rs`):

| `M` | Kept | A change | Consumers |
|---|---|---|---|
| a group | the total | subtract the old item's image, add the new one's: O(1) | `sum`, `count`, `any`/`all` (`Total` over an `Additive` homomorphism: `Plus`, `Count`, `Truth`) |
| a monoid | each 64-slot word's value, those in a segment tree (`SegTree`) | the word re-combined, its path: O(64 + log n) | `fold`, `reduce`, `product` (`Folded`; `reduce` adjoins an identity, `Adjoined`) |
| a semilattice | the winner and its tie count | O(1) unless the winner leaves | `max`/`min` and their `_by` forms (`BestSink`) |
| counts (a group) over the sort order | sorted blocks, each block's count, and per item a mark counted per block, in Fenwick trees (`Tree<T, L>`) | O(log n) | positions: `first`, `last`, `nth`, `take`, `position_of` (no mark), `position(p)` (a mark: `p`'s answer) |

The block value is the measure of Hinze and Paterson's measured trees:
the monoid evaluated on a block, so a structure over blocks holds monoid
values only. Which structure indexes them is the cheapest the algebra
allows: a Fenwick tree when the values form a group (prefix sums by
subtraction, and a search over them), a segment tree when they are only a
monoid. Ties broken by key make the order total, so `h` depends on the
collection alone, not on the order changes came in: the incremental
result is the from-scratch one. Parallel execution (§6) is the
homomorphism law itself, `h(xs ++ ys) = h(xs) · h(ys)`.

What this replaced (DESIGN_LOG 70): three group sinks (`SumSink`,
`CountSink`, `TruthSink`) are one; `FoldSink`/`ReduceSink` kept a
segment tree with a node per slot (four `Option<A>` per item at worst,
4.2 MB for 100,000 `u64`), now one leaf per 64 slots (66 KB);
`position(p)` kept two sorted trees, every item and the yes items, now
one tree with a mark per item (one byte) and the marks counted per block.
Changes: `position(p)` 132 → 118 ns, `fold` 104 → 100 ns, `map + sum` 92
→ 87 ns; the others within 0.5% in instructions.

The layout engine's attribute grammars (../docs/history/FRAMEWORK.md §5, sum trees) are
the same construct over trees instead of sequences: catamorphisms out of
an initial algebra. One measured block tree could serve both, and would
give folds in sort order (a sum over the top 20, prefix sums by rank) in
O(log n), which nothing offers yet.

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
- **Executors.** `incremental_iter()` runs on the sequential executor. `par_iter()`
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
| 3 | Every consumer an installed pipeline (`Build` is `__install` only; `collect` owns its collection). The order property (`KeyOrder`, `SortedBy<S>`, `Unordered`; items carry their order key). `sort_by` a stage; `first`, `last`, `nth`, `position`, `take(n).collect` on ordered chains (one order sink over sorted blocks); `sorted_iter` gone. `unordered()`: `collect` makes a bag, `max`/`min` break ties by slot | done 2026-12-05: change + `first` 374 → 285 ns, change + top-20 window 1,034 → 619 ns (no projection under the order); bag 147 ns vs keyed collect 179 ns per entry in or out. Execution (`parallel`/`sequential`) comes with step 5. `take(n).collect` is the window as an ordered `Vec` (readers re-run when it changes); a full sorted collection with per-position readers is later work |
| 4 | Lazy entry nodes: an entry gets a node only once its run reads a cell | done 2026-12-05 for outputs no one reads by key (sinks, bags): an entry runs under a placeholder reader and gets its node at its first read (`Graph::materialize`); source changes come from slot notices. `map(..).sum()` 101 → 82 ns a change, and no node or edges per entry. `collect` keeps a node per entry (its keys are read through them) |
| 5 | `combine` on sinks, and the chunked test executor in the fuzzers | done 2026-12-06 for groups (`sum`, `count`, `any`, `all`): `Additive::merge`, and `__chunked(true)` splits every sequential rebuild into random ranges (DESIGN_LOG 79). `max`/`min`, folds and the order keep one sweep |
| 6 | `par_iter()` on a parallel executor behind a feature: slot-range and block-range splits, two-phase reads | done 2026-12-06 for groups' rebuilds: `chain.par()` with feature `parallel` (slot ranges across `std::thread::scope`). Not done: block-range splits of the order, and entries run in parallel (the two-phase read log) |
| 7 | A `project` feeding a chain checks only the entries its run changed | done 2026-12-05 for sinks and bags (lazy entries read no source key): `project > map > sum` 144 ns a changed key at 10,000 (it was O(n)). A `collect` over a `project` still checks every entry: its entries read the source's keys, which read the projection's rule |
