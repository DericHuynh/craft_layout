# How craft_planes works

The [README](README.md) is how to use it. This is how it is built, why, and
what it was measured and checked at.

The engine stores families of typed values in columns and
tracks changes in bit planes. Reads pull derived values on demand. Effects
run at the end of a transaction or during `flush`. The engine tracks
dynamic dependencies and stops propagation when the result is unchanged.

For small native edits on Linux, use `hot::Watcher` and `cx.rule(&TOTAL)`
to replace pure scalar computations without recompiling the host. The
[rule example](../../ui/HOT_RELOAD.md#small-rule-edits-on-linux) shows
the trust requirements and how to run the gallery.

For broader native edits, enable `hot-reload`, call `craft_planes::hot::watch_sources!();`
before creating graphs in the binary, and run it with
`dx serve --hot-patch`. The [hot reload guide](../../ui/HOT_RELOAD.md)
covers automatic invalidation, `cx.live_scope` and compatible edits.

## Why did this effect run?

For a direct read set, use `cx.dependencies(cell)` or `cx.trace(|cx| ...)`.
Enable the `diagnostics` Cargo feature to follow transitive subscriptions,
name cells, and see where a notification stopped. It works with `no_std` and
`alloc`. Default builds omit the metadata, caller tracking and change clock.

```rust
craft_planes::root(|cx| {
    let items = cx.input(4_u32);
    cx.label(items, "cart items");
    let visible = cx.derive(move |cx| cx[items] > 0);
    cx.label(visible, "show cart");
    let badge = cx.effect(move |cx| cx[visible], |_, _| {});
    cx.label(badge, "cart badge");
    cx.flush();

    let before = cx.checkpoint();
    cx.set(items, 6);
    cx.flush();
    let report = cx.explain_since(badge, before);
    println!("{report}");
    let path = report.path_to(cx.cell_id(items)).unwrap();
    assert_eq!(path, [cx.cell_id(badge), cx.cell_id(visible), cx.cell_id(items)]);
    assert_eq!(report.nodes[&path[2]].changed, Some(true));
    assert_eq!(report.nodes[&path[1]].changed, Some(false));
});
```

The count changed, while the cart stayed visible. Equality at `visible`
prevented a second badge delivery. Inspect before `flush` to see pending
work. A `Dirty` rule needs to run. A `Check` rule may stay clean if a
dependency compares equal. For topology alone, use `cx.explain(badge)`.
Neither inspection runs rules or subscribes its caller. A lazy rule has
no recorded reads before its first run.

Each report owns a snapshot of the latest direct cell reads, with one node
per reachable cell. A branch change drops earlier edges. Checkpoints track
notifications including first computed values and mutable access. They do
not retain old values or an event log. Internal slots can lack metadata,
shown by `changed == None`. Collection-wide notifications can invalidate
a fold without a separate read edge per row. Model fields get nested names
such as `Account.profile.quota`. Reports print labels and source locations
and omit application values. Coordinates are local to one graph and may
be reused after disposal.

## The representation

- **Families by type.** All `cx.input::<T>` cells are slots of one family
  per `T`; all `cx.derive(f)` of one closure type, one family whose column
  holds each instance's closure (its captures) and value; effects alike. A
  `family` and a `keyed` collection are a family each. No node, no rule
  part, no boxed closure per cell. Derived families share one column type
  (FAMILIES.md step B): a key space (`Slots`, `Keys<K>`, a collection's
  slots) × a task (each slot's closure, one closure given the key, one
  given the entry): monomorphized, each as fast as written apart.
- **Maps.** `cx.map(collection, f)`: a value per entry, `f(cx, key,
  value)`, made when read and kept (`map_get`, `map_iter`,
  `depend_on`). Also over a projection (a `ProjectedMap`), a map, or a
  family (a family). `map.incremental_iter()` folds the members (`sum`, `count`,
  `min`, `max`, `fold`, `reduce`, `product`) by differences
  (`src/map_fold.rs`). Each sink keeps its member subscriptions and pulls
  the new or invalidated slots on demand. A missing member has no value.
  Member `k` is slot `k` of the collection: no key lookup of
  its own, and no reader edge to its entry: the collection's writes, which
  loop over their sinks already, raise the member of the entry written.
  Against a family whose members `get` their entry: 2.26x fewer
  instructions when every member reruns (a cell they read changed, 10,000
  entries), 1.29x for single-entry writes (`examples/profile.rs`, `map`,
  `mapwrite`).
- **Marks are planes**, interleaved per block of 64 slots (`[u64; 8]`):
  dirty, check, computing, present, pending, deliver, general. A slot's
  marks share a cache line. Effect delivery visits the blocks that
  acquired pending bits in the current round, in slot order.
- **Edges.** A slot's readers are one word: a reader in place, or an index
  of reader groups by family. Small groups use bounded lists. Large groups
  use trees keyed by family or by occupied 64-slot word. A write reaches
  dense readers a word at a time and skips gaps after readers leave. A
  slot keeps one source in place or an index into its source list. Reads
  are deduplicated on one shared stack.
- **Values.** Derived values in chunks that never move (written while
  others are borrowed); inputs in a `Vec` (written only through
  `&mut Cx`); `state` cells packed by rank in blocks of 64, a cell at its
  default costing its bit.
- **Groups** (`src/group_by.rs`). `group_by(f)` and then a fold: one sink
  with a fold a group, writing a projection by group. A reader of one group
  runs again only when that group's fold changes. A map's `collect`, and
  what follows it, is the same sink over the map's members.
- **[Composable reducers](FANOUT.md)**. Use
  `rows.incremental_iter().fold_with(cx, sum().fanout(count()))` for one reactive
  result. Ordinary Rust iterators use `fold_with(reducer)`. Explicit
  old/new row streams use `reducer.maintain(transform)`.
- **Chains** (`src/chain.rs`). `keyed.incremental_iter()`, then stages (`map`,
  `filter`, `filter_map`, `inspect`) composed into one call per entry,
  never stored; then a sink, one cell: `sum`, `count`, `any`, `all`,
  `min`, `max`, and in the keys' order or `sort_by_key`'s (stages may
  follow the sort) `first`, `last`, `nth`, `position_of`, `collect`, a
  window of it (`skip`, `take`, `rev`). Every sink is one column type
  folding by differences (an `Agg`: add an item, take one off, show): a
  write notes the entry's first value before, and the sink takes off what
  the stages gave for it and adds what they give now. Ordered sinks keep a
  `BTreeMap` by (sort key, key). A filter after `skip` or `take` is a step of
  the window: the entries it leaves out stay in the order, each with the
  number of the filter it failed, so the steps before it count them, and a
  read leaves them out from that step on. Only an order with such a filter
  keeps them (`Kept`). A cell the stages read folds everything again, and so
  does any change once a stage has used `untrack` (what it gave for the value
  before cannot be worked out again). Monomorphized: `sum` 4.7% fewer instructions than the sum it
  replaced, a mapped sum the same; every other workload unchanged.
  Checked by `tests/chains.rs`, `tests/random_windows.rs` (any mixture of
  filters, maps and windows against an `Iterator`), the model
  test (a filtered count and a sorted `first`, both reading a cell) and
  the differential test (count, max, a sorted window, `any`, `last`
  against a fresh evaluation). `unordered()` is a bag: its `collect` a
  `Vec`. `sort_by(compare)` orders by a comparator (its keys compare
  through the sink's own comparator: one `Ordered` type for every sort);
  `fold`, `reduce` and `product` keep a segment tree over the entries'
  slots. They share changed paths, giving O(log n) for one edit and
  O(k log(1 + n/k)) for k distinct slots in a fixed tree of capacity n.
  Use `cx.update_keys(rows, &keys, |key, value| …)` for in-place edits.
  Sorted keys share a cursor. See [ordered changes](ORDERED_CHANGES.md)
  for the algorithm, the virtual-list height tree, the AVL rank index,
  and the scope of the machine-checked equivalence proofs. Growing a fold
  adds storage pages and new ancestors without rebuilding old subtrees.
- **Projections** (`src/project.rs`): collections a cell writes.
  `cx.project(|cx, out| …)` edits one through a `Draft` (`insert`,
  `remove`, `reconcile`, `clear`); a chain's `collect` in key order keeps
  one entry by entry (a write to an entry runs its stages alone). A
  projection is two families made one after the other: its collection and
  its producer (the next family's slot 0), so its handle finds the
  producer with no lookup. Every read of it (`get`, `iter`, `len`, a
  chain's sink, `depend_on`) brings the producer up to date first and
  reads it; the producer is never a change, so a reader runs again only
  when an entry it read changed. Its whole-read proxy reads the producer
  (else a reader checked past the proxy before the producer ran would miss
  the producer's writes: found by the model test). Writes compare: an
  equal value changes nothing. Reads take a `Collection` (a collection's
  or a projection's handle); `PRODUCED` is a constant, so a plain
  collection's reads and sinks test nothing (sink columns are
  monomorphized with or without a producer).
- **Keys.** A family's members and a collection's entries find their
  slots by sorted blocks of at most 128 keys (`src/sorted.rs`), each
  block's last key in one contiguous list: a lookup halves down to 8 keys,
  then counts the keys before it over exactly 8 (unrolled, a vector compare
  for numbers); keys made in rising order fill their blocks. Against the
  `BTreeMap` it replaced: keyed insertion 55.5 -> 36.1 ns, a family member
  read 47.9 -> 41.2, a row lookup the same (45.3, 45.0); an entry 61.6 ->
  50.8 bytes, 0.17 -> 0.02 allocations.
- **The pull is iterative**: a check walks an explicit stack, runs go
  upward, each reading only fresh values.

## Tracking: `track`, `untrack`, `depend_on`

In a rule, every read is a dependency: a rule's body is a track block.

| | value | no value |
|---|---|---|
| a block | `cx.untrack(\|cx\| …)`, `cx.track(\|cx\| …)` | |
| one handle | `cx.untracked(h)`, `cx.tracked(h)` (`&T`) | `cx.depend_on(h)` |
| in a future | `untrack(\|\| …)`, `track(\|\| …)`, `h.get()` | `h.depend_on()` |

- An untrack block's reads are no dependencies (cells are still brought up
  to date); a track block inside it makes them dependencies again, at any
  depth. Any read works inside, and a block may return a reference.
- `depend_on(h)` depends on `h` without reading it: a trigger, an async
  cell (no stop if unanswered: the rule runs now and again on the answer),
  a whole collection (any insert, removal or change, nothing walked), a
  family as a group (a member's value changes, or a member is made by
  another's read; members recomputing to the same values are no change).
- A key missing from a collection, read in a rule, takes a slot of its
  own (no value) that the rule reads: its arrival wakes that rule alone (a
  selection's rows: two run, not all).
- **Order.** `iter` goes over a collection's entries in the order they were
  added (`src/arrivals.rs`). While each entry came at the last slot there
  was, that is the slots' order and nothing is kept. The first entry that
  takes an older slot (one a removed key left, or one made for a missing key)
  links and numbers them all, twelve bytes a slot, from then on for good. A
  write leaves an entry where it is; a key back comes last. Reads never write
  the links, so a loop holds them while it asks for missing keys. The numbers
  tell which of two entries came first: a projection's kept keys keep their
  places, and those a run lets in come by them. Folds go by slot: their trees
  are over slots.
- A family or collection read whole (`depend_on`, `iter`) is a cell: its **proxy**, a slot of one `Whole` family, made on the
  first whole read. A family's proxy reads every member (one edge each,
  one more when a member is made); a collection's reads nothing and is
  raised by its writes. From there it is an ordinary dependency:
  reconciled (dropped when no longer read), cut by `untrack`, recorded on
  `settle`'s threads; a proxy's run brings all members up to date and is
  a change. No new test on the hot paths: instruction counts within 0.1%
  of before on every profile workload.
- `Handle` (what `on_change`, `is_pending` and the Dioxus stores take) is
  for cells only: a family's or a collection's handle names no slot (its
  slot is `u32::MAX`, `WHOLE`), so `cx.on_change(keyed, …)` does not
  compile (it used to watch entry 0, the handle's slot).
- Mechanism: an untrack block notes where the rule's reads end and cuts
  them back when it ends (a guard, so a panic or a stop cuts too); a track
  block inside saves its reads aside, put back after the cut. The block
  names its rule by the running cell's id, not by where its reads start (a
  nested run, a cell the block refreshes, may start there too:
  `a_cell_refreshed_in_an_untrack_block_tracks_its_own_reads` fails with
  that). Nothing is checked on the read path; the running rule is never
  cleared, so a stop is still a stop. Instruction counts unchanged.
- Tests: `tests/tracking.rs` (15).

## Async cells

`derive` of a rule returning a future makes an async cell in `src/tasks.rs` on both std and no_std targets. A rule returning a value makes a synchronous derived cell, chosen
by the compiler (`Value<Now>` / `Value<Later>`, a marker on the return
type: the closure's `cx` is still inferred), with no poll or check.

```rust
let user = cx.derive(move |cx| {
    let id = cx[user_id];                 // tracked
    async move {
        let u = fetch(id).await;
        let p = prefs.get();              // tracked too, after the await
        (u, p)
    }
});
```

- The future is polled at once, in its slot (never moved, never boxed): one
  that does not wait answers within the run. One that waits is kept, the
  cell loading; its waker queues it, and `cx.poll_ready()` polls the woken
  ones (`cx.on_wake(f)` tells the host).
- With `std`, handles can read themselves during a poll through `h.get()` (a clone), `h.with(f)` (a
  look), tracked. A reference never spans an `await`. A read checks the
  handle's family, kind, value type and slot (a foreign handle panics).
- Latest wins: a source change drops the future in flight (cancelling it)
  and the rule runs again from the start (at the next pull, or at the
  future's wake); stale wakers carry an old run number and are ignored.
- Answers keep the equality cutoff; the last answer stays readable while a
  new one is in flight (`is_pending`, `latest`).
- Use `cx.when_ready(move |cx| Some(*cx.latest(answer)?), |_| 0)` for a
  portable first read. A missing value selects the fallback and keeps
  dependencies tracked. The legacy direct index into a pending cell
  requires std and unwinding to suspend a rule. On panic-abort builds
  and no_std targets, call `latest` before using the value.
- An async cell that stops on an unanswered cell runs again when that one
  answers, and not before.
- Tests (`tests/async.rs`): immediate answers, landing and holding,
  cancellation and stale answers, the last answer while revalidating, reads
  after an await, restart at the wake, equal answers, an effect over two
  async cells, async reading async, disposal of futures in flight, wakes
  from other threads, foreign handles, `settle`; and random graphs of sync
  and async cells with random writes, releases, pulls and polls, checked at
  rest against their formulas (20,000 seeds: 207,000 requests, 82,000
  cancelled).

### Models (`src/model.rs`)

`#[derive(Model)]` from `craft_macros` makes a struct's fields cells of
their own. A model is its value (an input: `cx[app]` reads the whole) and
a slot per field in its type's family (no values: readers and marks), in
pre-order, a nested model's fields after its own slot. A field's read
records its slot; a write marks the field's slot, those below it, those
above it (its nested models: their whole readers) and the whole input:
a change goes up a model, never sideways. `cx.fields(m)` lends every
field at once, each marking on its first write. `cx.cells_of(collection,
key)` gives an entry's model cells: a field write is also a write to the
entry (sums, iteration, its whole readers); the entry written whole
(`insert`, `remove`, `get_mut`) reaches its fields' readers through a hook
on the collection's `notify` list in a map's place (slot `s` raised, read
by entry `s`'s field slots), which a field write takes off meanwhile. A
first try added a branch to the collections' write loop and cost 0.2 to
1.4% (codegen of the loop): the hook rides the maps' existing branch.

### Tasks, resources and actions (`src/actions.rs`)

See [the UI guide](../../ui/ASYNC.md) for end-to-end examples.
The [owned transaction prototype](UNIFIED_TRANSACTIONS.md) accepts both
`|tx|` and `async move |tx|` without a mutable binding. It includes a
comparison of read semantics, allocation counts and timings.

- `cx.transaction(|tx| ...)` reads its own writes and batches effects.
  For local async work, use `cx.transaction(staged(async move |mut tx| ...))`.
  Both support `tx.set` and `tx.update`. The async form queues edits until
  completion and returns a cancellable action handle.
- `cx.transaction(try_staged(start, done))` publishes queued writes only on
  `Ok`. The completion callback receives the result in the same batch.
  Cancellation discards both. The existing `cx.atomic(start, done)` uses
  the same mechanism. `atomic_with` adds an immediate optimistic start hook.
- `cx.subscribe(stream, item, closed)` delivers ordered stream items until
  EOF or cancellation. Duplicate wakes coalesce per slot and generation.
  `poll_ready_budget(n)` bounds work and reschedules remaining wakes.
  `poll_ready()` uses a default limit of 1,024 entries.


- `cx.task(future, done)`: the future is polled at once, then when woken
  (`poll_ready`, its wake id outside every family); `done(cx, output)`
  runs in a transaction of its own. `cancel(task)` drops it.
- `cx.resource(source, fetch)`: an async cell fetching for `source`'s
  question and reading a reload counter. `reload` bumps the counter and
  starts the fetch at once, quietly (Solid 2.0's `refresh`): nothing is
  pending; outside actions nothing is held, inside one the answer is held
  until it lands. `reset(h)` reloads every resource `h` read.
- `cx.affects(h)` in an action: `h`, and what reads it, is pending until
  the action ends (Solid 2.0's `affects`; outside an action it panics).
- `cx.loading(content, fallback)`: a rule that catches a stop and keeps
  what it read; it waits like an effect (raised when an answer lands:
  what stopped stays dirty, so the answer does not reach it through its
  sources). A cell that stops is read by the frame that pulled it.
  `cx.catch(content, fallback)`: a rule over a `Result`.
- `cx.action(start, done)`: `start`'s optimistic writes show until the
  action ends: its future has finished, work that joined it has left
  (`join_action`, `leave_action`), and resources reloaded in it have
  answered (then they reveal in the same transaction as the undo: never
  back to the old value). `cancel_action`; an action made in a scope is
  cancelled with it.
- `cx.optimistic(source)`: the newest write of an overlay (each by its
  action), else `source`; an action's end takes off its own writes only.
  `set_optimistic` outside an action panics: nothing would end the write.

## Scopes and disposal

`cx.scope(|cx| …)` owns the cells, effects, watchers, collections and child
scopes created during the build. Use `cx.scope_in(parent, …)` to add a
child later. `cx.this()` identifies the current owner. Disposing a scope
ends its children first, then runs cleanup callbacks in reverse registration
order. At the root, cleanups run when the context ends.

- A host's closures run within what was around them where they were made: the
  last parameter of its brand (`Fresh<'r, 's, 'p, A>`, `A: Around`) is taken
  as each is kept (a rule, an effect's apply, a handler, a cleanup, a task and
  each poll of its future, a chain's stages, a staged write) and put round
  each run. `()`, every other context's, has no size and does nothing.
- Under `fresh`, an effect or watcher that installs more work during delivery
  does so in its original scope. A delayed task resumes in its owner even if
  a different scope calls `poll_ready`. Disposal cancels pending tasks,
  subscriptions and actions. Capture a cancellation token if a worker
  outside the graph needs to stop too.
- A callback can dispose its own scope. Registration into the retired scope
  is rejected. The callback can finish using its existing borrows. The graph
  drops the closures, inputs and private family rules before releasing their
  `cx.alloc` storage. An active child also keeps its parent's storage alive.
- A `Child` can be disposed or used with `scope_in`. Only an appropriately
  branded `Scope` can be entered. `Parent` is sealed to preserve that
  distinction.
- In a default (`Dynamic`) context a handle carries, with its context's
  number, how many times its place had changed hands when it was made. So a
  handle kept past its cell, family or collection panics when it is used,
  also after the place went to another. `cx.is_alive(h)` asks. A named
  brand's handles are 8 bytes and carry nothing: there a disposed cell's
  handle may name its place's next owner. Under `fresh` such a handle does
  not compile.
- A scope that ends leaves nothing: its families' and collections' numbers,
  its inputs' values and its edges are given back
  ([scope places](tests/scope_places.rs), and [a soak](tests/soak.rs) that
  opens and closes for as long as asked and checks the heap).
- Ordinary writes are immediately visible. If a transaction unwinds, the
  next flush delivers outstanding changes. A successful staged transaction
  publishes the queued writes together. Cancellation or an error discards
  the queue, even when another reference to the mutation survives.

See [owner delivery](tests/owner_delivery.rs), [scope teardown](tests/fresh_lifecycle.rs),
[input lifetimes](tests/input_lifecycle.rs) and [async cases](tests/async_work.rs)
for executable examples. [Scope tests](tests/scopes.rs) exercise slot reuse,
child disposal and randomized updates against a direct model.

## Threads and Dioxus

- **Brands: a handle works only with its own context.** A handle is a
  family number and a slot; used with another context it would read that
  context's slot, of another type maybe (undefined behaviour). `Cx<M, B>`:
  - `Dynamic` (the default): a handle also carries its context's number,
    checked on every access, release builds too. Handles are 16 bytes.
  - a named brand (`brand!(pub App);`, `Cx::<Local, App>::new()`, handles
    `Input<T, App>`): a handle of another brand does not compile, handles
    are 8 bytes and nothing is checked. A brand names one context in the
    whole process (a handle outlives its context, so a later context of
    the same brand could be handed it): a second one panics when made.
  - a fresh brand (`craft_planes::fresh(|cx| …)`, handles
    `Input<T, Fresh<'r, 's, 'p>>`): each call has a lifetime `'r` of its own,
    so the compiler tells contexts apart, handles are 8 bytes and nothing
    is checked, and contexts may be made without limit. A handle cannot
    leave the call nor be used with another context (`compile_fail` docs).
    What cells hold, and rules capture, need only outlive the caller's
    `'env` (not `'static`): a rule may borrow from around the call. Bounds
    say this as `Outlives<B>` (`'static` for the other brands). Families
    are keyed by their types with lifetimes erased (one context has one
    `'b`), columns stored with their lifetime bound erased (the context
    ends within the call). `fresh_shared` for threads (scoped).
    Its scopes have brands of their own: `cx.scope(|cx| …)`'s build sees
    `Fresh<'r, 'c, 's>`, `'c` the build's own lifetime within the parent's
    `'s` (implied). A handle works in its scope and those within it
    (`Under`: same `'r`, scope outliving the context's): a parent's in a
    child or grandchild; a child's kept by its parent, or written into a
    parent's cell, does not compile. So no handle of a fresh context is
    used after its scope ends: the run-time dead check is for the other
    brands. (`Dynamic` and named brands are `Persistent`: their scopes'
    builds see the context's brand.)
  The Dioxus stores use `Dynamic`: hooks keep handles anywhere, so
  `'static`, and `'static` tells no contexts apart.
- **Modes.** `Cx<Local>` (the default) may hold anything (`Rc`, UI
  handles). `Cx<Shared>` holds only `Send` values, rules and effects (its
  creating methods require `Holds<Shared>`; rules and effects receive a
  `Cx<Shared>`, so nothing they make escapes the bound) and is itself
  `Send`: a whole context moves to another thread. Neither is `Sync`: a
  read may refresh.
- **`SharedCx`** (`std` feature): a `Cx<Shared>` behind a lock,
  `Clone + Send + Sync`: any thread `write`s (edits, then flush on that
  thread) or `read`s. Handles are plain ids (`Copy`, `'static`, `Send`,
  `Sync`) and carry their context's number in debug builds, so one used
  with another context panics instead of reading another's slots. A thread
  may read inside its own `read`; any other use inside its own `read` or
  `write`, a rule that `settle` runs on a pool's thread included, panics.
- **Effects run in creation order**, across families: each effect (and
  watcher) has a creation number; a flush round gathers the pending ones
  and delivers them in that order (one family needs no sort; several, a
  stable sort merging their runs). Effects an apply makes pending go to
  the next round. The differential test compares delivery with
  registration order for two interleaved effect types.
- **`on_change(h, f)`.** An output that calls `f` when cell `h`'s value
  changes, by the cell's own equality cutoff, without cloning it.
- **Dioxus (`dioxus` feature).** `Store` (an owned `Cx` behind `Rc`),
  `use_store()`, `store.get(h)` / `store.read(h, f)` (subscribing the
  running component or memo, through `ReactiveContext::current()`), and
  `store.write(|cx| …)` (edits, then flush). Each cell a component reads
  gets one watcher holding Dioxus' subscriber list; a changed cell marks
  its subscribers dirty. A component reruns only when a cell it read
  changed: a derived value recomputed to the same result reruns nothing.
  `SyncStore` (over `SharedCx`) is the counterpart of `SyncSignal`: a
  write on any thread wakes its readers. Its watchers' lock is taken only
  inside the context's, and readers are marked dirty with their list
  unlocked. `tests/dioxus.rs` checks both on
  a `VirtualDom`.

## Settling on several threads

`Cx::<Shared>::settle()` (`std` feature) brings every derived cell and
family member up to date in levels, each level's rules on a thread pool
(rayon-core):

- **Memory.** A block of marks (64 slots) is one aligned cache line;
  value chunks start on a line, and from slot 64 on at a multiple of 64
  slots. Threads claim whole blocks (64 slots, 64 bytes of values or
  more), so no two threads write one line.
- **A pool handed in.** `Pool::new(n)` and `cx.settle_in(&pool)`
  (`settle()`, `settle_on(n)`: a pool for the process, made at first use).
  Thread `i` of the pool owns the `i`th of equal runs of the context's
  blocks, by place: the same blocks go to the same thread settle after
  settle, warm in its core's cache. The level is cut at those runs and
  each thread's results come back in thread order (rayon's `broadcast`):
  the commit walks them as one array, no lock. A thread done with its run
  takes blocks from the others' (a cursor per run, each on its own line).
  Against one shared counter: 100,000 cells of a 1 ns rule 5.8 -> 5.4 ns
  per cell on 16 threads, 7.2 -> 6.4 on 4; 10,000 cells 10.5 -> 7.1 on 8.
- **Effects: `flush_in(&pool)`.** Each round settles the derived cells and
  the pending effects' computes on the pool (a compute is pure, as a rule;
  the commit sets the deliver marks a block at a time), then delivers on
  this thread, in creation order. Nothing is written between, so the
  deliveries are `flush`'s. (`settle` leaves effects: a write before the
  flush would compare with the settled value, not the delivered one.)
  100,000 effects of a 1 ns compute: 18.3 ns per effect by `flush`, 7.7 on
  16 threads; 10,000 of a 300 ns compute: 316 -> 31.7.
- **No locks.** The pools for `settle_on(n)` are found by their size
  (a `OnceLock` each). `Writer`'s inbox is a lock-free stack: a send
  pushes a node (one allocation, the edit in place after a header with
  its run function) by compare and swap; `receive` swaps the whole stack
  out and turns it around into the order sent (no node is popped alone:
  no ABA). An edit that panics stops no other: all are applied,
  and the first panic goes on at the end, as an effect's does. One thread: 32 ns
  per edit, as the mutex; four sending: 54 (mutex 86); eight: 65 (132).
  Miri passes the writer tests; on `settle`, Miri's stacked borrows stop in
  crossbeam-epoch (rayon's deque) before reaching this crate.
- **Block runs.** A column runs a claimed block in one call: one indirect
  call for 64 slots, each slot's place in the chunks found from the
  block's (from block 1 on, a block is in one chunk of every column), the
  rule called only from the column's `run` (a closure with one caller is
  inlined into it; a second call site cost the lazy path 4%). Before the
  rules, two masks a block from its 64 contiguous words, compared as
  32-bit halves (vector compares every x86-64 has): the slots reading one
  cell always fresh (no walk of their sources; the same sources if they
  read just it) and the slots with readers. The thread's state has no
  destructor (no check that it is alive, an access). One thread: 322M ->
  270M instructions for 100,000 cells settled 11 times; 14.2 -> 12.4 ns a
  cell, effects 17.0 -> 14.4; the lazy paths unchanged.
- **Levels.** A level is every derived slot marked dirty or check,
  gathered a word at a time. Nothing shared is written while threads run
  but the claimed slots' values, so a thread sees which sources are not
  fresh (the slot waits for a later level, not run) and compares a rule's
  reads with its sources (the same, as most are: nothing kept).
- **Commit,** on one thread, a block at a time: three words of marks for
  64 slots, then the readers of values that changed, the sources of slots
  that read something else.
- **Stops.** A rule that would refresh a cell (one it never read: a first
  run has no sources yet) stops, keeps what it read and that cell as its
  sources, and waits for a later level. One that would make a family
  member, or whose source is a sum not fresh, runs alone after the commit.
  On the random graphs of `tests/parallel.rs`: 5.60M runs on threads,
  0.62M stopped to wait (mostly first runs), 0.13M ran alone.
- **When threads are used.** Cells that are cheap and wait on each other
  are slower on threads than read one by one: handing one over costs about
  100 ns. So the first level's first ready cells (64 at most, 15 us at
  most) run on the calling thread, timed. What is left then goes to the
  pool if it is worth waking (60 us of work), and, where most cells wait on
  others, if a rule takes 250 ns or more (2.5 us where fewer than 16 are
  ready at a time, as in a chain). Otherwise this thread does it. Values are
  the same either way. `examples/settle_shapes.rs` compares shapes:
  before, 4 threads took 2 to 6 times as long as reads on the cheap
  layered ones and the chain; now they take about as long.
- **Part of the graph: `settle_for(&pool, cells)`** settles what `cells`
  need and leaves the rest, where `settle` computes cells nobody may read.
- **Cost on one thread.** The read paths check for a parallel run with
  the `std` feature only: about 10 instructions per write + read (+3.5%
  instructions, within noise on the clock).

`examples/parallel.rs`, ns per cell (settle, then read all on one thread;
16 threads):

| | reads | 1 | 2 | 4 | 8 | 16 |
|---|---:|---:|---:|---:|---:|---:|
| 100,000 cells, a 1 ns rule | 14.6 | 12.4 | 8.0 | 5.6 | 4.7 | 4.6 |
| 100,000 cells, a 15 ns rule | 35.9 | 32.7 | 18.4 | 10.8 | 7.3 | 6.4 |
| 10,000 cells, a 300 ns rule | 302.6 | 291.5 | 152.8 | 78.9 | 43.6 | 28.7 |
| 1,000 cells, a 3 µs rule | 2866 | 2897 | 1524 | 770 | 403 | 235 to 440 |

Gathering per slot (each slot's sources looked at on one thread) and
committing per slot were the cost of cheap rules: 100,000 cells of a 1 ns
rule took 14.0 ns per cell on 16 threads before, 5.8 now.

## Against Dioxus' signals

`examples/dioxus_compare.rs`, `examples/dioxus_memory.rs` and
`examples/dioxus_churn.rs` (`--features dioxus`): dioxus-signals 0.7.10 in a
`VirtualDom`'s app scope, run as an app runs them: a write, then the
scheduler's queued tasks (`process_events`: memos recompute, effects run),
then the reads. Effects are made as `use_effect` makes them (a reactive
context and a task).

Measured in December 2026 with version 0.2.0, on a shared 4-core Xeon at
2.1 GHz; each figure is the best of five, and runs differ by some 5 to 10%.

| ns per op | dioxus | craft_planes | |
|---|---:|---:|---:|
| scalar write + read through one memo | 610 | 30 | 20x |
| the same, scheduler run once per 1,000 writes | 444 | 30 | 15x |
| 1,000 memos over one signal: write, read all (/memo) | 797 | 26 | 31x |
| the same, the memos of 64 different closures (/memo) | 1,133 | 37 | 30x |
| 10,000 memos over one signal (/memo) | 3,145 | 26 | 122x |
| the same, the memos of 64 different closures (/memo) | 3,520 | 36 | 97x |
| 1,000 rows of three memos and an effect: write one row | 3,300 | 231 | 14x |
| deep chain of 1,000: write + read end (/node) | 775 | 44 | 17x |
| 10,000 effects over one signal: write + run (/effect) | 3,203 | 24 | 136x |
| diamond through an effect (/transaction) | 2,411 | 203 | 12x |
| same value written + read through one memo | 567 | 28 | 20x |
| making a signal and a memo over it (/pair) | 1,732 | 35 | 49x |

| live heap per thing | dioxus | craft_planes | |
|---|---:|---:|---:|
| signal / input u64 | 120.0 B, 2 allocations | 34.0 B, 0 | 3.5x |
| memo over one signal (with it, read) | 1217.9 B, 20 | 115.9 B, 0 | 10.5x |
| effect over one signal (with it, run) | 793.9 B, 11 | 132.5 B, 0 | 6.0x |
| memos over one shared signal (/memo) | 879.8 B, 13 | 98.3 B, 0 | 8.9x |

| ns per row | dioxus | craft_planes | |
|---|---:|---:|---:|
| mount + run + unmount: a signal, a memo, an effect | 6,890 | 307 | 22x |
| dependency switch (memo + effect): write, run, read | 2,340 | 102 | 23x |

What these do not show:

- **The rows over 30x are the engine's best case.** Thousands of cells made
  by one closure, all reading one cell, sit side by side in one table and are
  marked 64 at a time. The rows of 64 different closures are nearer to an
  app, and still kind to it: 1,000 memos of 64 closures are 16 of each. An
  app's cells look most like the rows of 10 to 20x.
- **The rules do next to nothing** (an addition or an exclusive or). What is
  measured is the engines' own work, not an app's: where a rule formats a
  string or a screen is drawn, that decides the time, not this.
- **Dioxus' scheduler is part of its figures**, as an app pays it. An app that
  writes a lot between two frames pays it once (the second row).
- **Memory is of `u64` values**, with room a table has spare counted for
  thousands of cells. A table with a single cell still has room for 16, so
  a program of many closures used once each saves less.

Mount and unmount: a round mounts 1,000 rows, runs them, unmounts them.
Dioxus' rows are child components (its memos are freed with their
component's scope: `with_owner` frees signals but not a memo's reactive
context or task), mounted and unmounted by rendering, their tasks run by
`process_events`; the example checks they render, their effects run, and
their hooks go. So its figure includes rendering. Ours: a row is a scope,
disposed; its slots are reused by the next round's rows.

How they differ:

- **Push to the next link, then pull.** A Dioxus write marks the memos
  that read the signal dirty (each memo's reactive context sends a
  message to its task); a memo that reads a memo hears of it only when
  the first recomputes. Read straight after a write, the end of a chain of
  two memos is stale (11 for 21; printed by the example) until the
  scheduler has run the tasks. Ours mark the whole downstream (dirty, then
  check) at the write, and a read pulls: always fresh, no scheduler.
- **A memo is many objects:** a signal (a generational box), its update
  state, a reactive context with a set of subscriptions, a task and a
  channel: 13 to 20 allocations. Every recompute clears its subscriptions
  and subscribes again (a `HashSet` behind a `Mutex` on each signal). Cost
  per memo grows with their number (797 ns per memo at 1,000, 3,145 at
  10,000), likely cache: the objects are scattered.
- **Ours:** a slot in its type's family, marks a bit per slot, edges a
  word, reads deduplicated in place; nothing allocated per cell.
- **Threads.** Dioxus: `SyncSignal` (a signal behind a lock), one
  scheduler on the UI thread. Ours: `Cx<Shared>` moves between threads,
  `SharedCx` and `Writer` write from any, `settle` computes on several,
  and the Dioxus bridge (`Store`, `SyncStore`) gives components our cells.

## Writing the value a cell already has

`cx[h] = v` hands out `&mut T` before the value is written: every write
through it is a change (readers that recompute to
the same result stop it there, and effects compare their results, so a
same-value write reruns direct readers only). `cx.set(h, v)` (inputs and
state cells, `T: PartialEq`) compares first: an equal value marks nothing.

Comparing writes through `cx[h]` was built and measured (December 2026):
`Copy + PartialEq` values kept their old value by a copy of their bits
(chosen by specialization) and were decided at the next pull. A same value
came to 4.5 ns against 15.7 ns now, a new value cost about 2 ns more. It
was removed for simplicity (no specialization, no pending writes); `set`
remains the comparing write.

## Checks

- `tests/differential.rs` evaluates random programs from scratch at every
  flush and compares values and effect deliveries, including their order,
  with the running engine. The default is 3,000 seeds. Override with
  `SEEDS=100000` for a longer run.
- [Proofs and regression checks](../README.md) explain the Verus entry
  points, executable kernels, independent models and trust boundaries.
- `tests/threads.rs`: a `Cx<Shared>` with rules and an effect moves to
  another thread and keeps working; a handle of another context panics
  (release builds too); a named brand's handles are 8 bytes and a second
  context of the brand panics. The crate docs' `compile_fail` examples: a
  handle of one brand used with a context of another.
  The crate docs' `compile_fail` examples: a `Cx<Shared>` rejects an `Rc`,
  in a rule and inside an effect.
- `tests/dioxus.rs` (`--features dioxus`): the bridge, above.
- `tests/parallel.rs`: twin contexts, the same random graph and writes
  (dynamic dependencies, untracked reads, members, missing keys, same-level
  reads); one settles on 4 threads, the other is read on one: every value
  and effect delivery equal. A rule panicking on a thread reaches the
  caller.
- `tests/effects.rs`: effects writing cells other effects read, untracked
  reads.
- `tests/model.rs`: random graphs (inputs, rules over cells, members, a
  family `depend_on`, a collection iterated, keys present or missing,
  `depend_on`, untracked reads, branches; a sum, a mapped sum reading an
  input; effects; transactions) against a model, checking runs as well as
  values: every rule's value is the model's, every run has a cause
  (something it read last time differs now), none is missed (after reads,
  what each read last time is what it reads now), effects deliver the
  settled value and never the same twice. Locally and settled on 3
  threads; 100,000 seeds. Seeded mutants (a member made not raising the
  proxy, a write not raising it, a proxy run not refreshing members) each
  fail it. It found: a group reader rerunning for members it made itself
  through a rule it read, and a member made during a check not rerunning
  a group reader already checked past the proxy.
- `tests/collections.rs`: families, collections, sums, state cells,
  `on_change`, transactions, and panics: a rule that panics (caught
  outside every rule) leaves the graph sound, the slot runs again (no
  false "cycle"), unrelated reads are outside any frame; an effect that
  panics in `flush` is delivered by the next flush. (Reads outside a rule
  carry a guard, on the compare `record` made anyway: a panic resets the
  frames; slots left computing are dirty again, a value they had leaked.)
- `tests/memory.rs`, `examples/compare.rs`: the numbers below.

## Historical results (x86-64, release)

Memory, live heap bytes per thing:

| | retired engine | craft_planes | |
|---|---:|---:|---:|
| input u64 | 54.1 | 34.0 | 1.6x |
| derive over one input (with it) | 179.5 | 115.9 | 1.5x |
| effect over one input (with it) | 544.0, 3 allocations | 131.9, 0 | 4.1x |
| bool flag at its default | 54.1 | 19.0 | 2.8x |
| keyed entry, unread | 67.6 | 50.8 | 1.3x |
| keyed entry read by key in a derive | 247.1 | 164.7 | 1.5x |
| keyed entry under map + sum | 142.2 | 50.8 | 2.8x |
| the same, the map reading a cell | 199.8 | 50.8 | 3.9x |
| family member (read) | 194.8 | 67.0 | 2.9x |

(Handles of the default brand are 16 bytes: a rule capturing one is 8
bytes larger than with a named brand.)

Speed, ns per op (best of five), original engine workloads:

| | retired engine | craft_planes | |
|---|---:|---:|---:|
| shared cell read by 10,000 chain entries (/entry) | 27.0 | 3.3 | 8.2x |
| shared cell read by 10,000 family members (/member) | 60.0 | 50.0 | 1.2x |
| shared cell read by 10,000 effects (/effect) | 40.5 | 17.9 | 2.3x |
| scalar write + read through one derive | 22.5 | 18.8 | 1.2x |
| in-place vector push + read | 21.7 | 19.1 | 1.1x |
| 10,000 independent bindings (/binding) | 23.6 | 21.7 | 1.1x |
| 200,000 independent bindings (/binding) | 25.0 | 22.1 | 1.1x |
| 10,000 shared bindings (/binding) | 21.0 | 15.7 | 1.3x |
| one rule reading 10,000 inputs (/read) | 5.5 | 3.1 | 1.8x |
| deep chain of 1,000 (/node) | 24.4 | 27.6 | 0.88x |
| diamond through an effect (/transaction) | 140.2 | 149.5 | 0.94x |
| dependency switching | 50.7 | 43.3 | 1.2x |
| keyed insertion (/insert) | 57.6 | 56.7 | 1.0x |
| row mutation + fold + key reader | 58.5 | 44.5 | 1.3x |
| making an input and a derive (/pair) | 74.1 | 20.4 | 3.6x |

### Sparse updates

Run `cargo run --release --features std --example graph_scaling` to vary
family size and affected readers independently. Setup and subscription
churn happen before timing. Each result is the median of nine batches of
2,000 writes and settles, after 20 warmup updates.

Large reader indexes take O(log n) per edge insertion or removal.
Routing to the occupied words and draining pending effects take at most
O(k log n), where k counts the edges visited or effects queued. The
fresh-slot check is O(1).
Full parallel settling, selector discovery, and application rules have
their own traversal costs.

Compared with `046ed83` on one AMD EPYC 9V74 logical CPU, using Rust
1.100.1 release builds. Values are medians of three process runs.

| Workload | Baseline ns | Indexed ns |
|---|---:|---:|
| One pending effect in 1,024 slots | 58.6 | 51.0 |
| One pending effect in 262,144 slots | 5,468.0 | 50.3 |
| One reader left after churn in 1,024 slots | 73.0 | 29.3 |
| One reader left after churn in 262,144 slots | 10,435.4 | 29.7 |
| Write and flush 10,000 effects, per effect | 22.1 | 22.7 |
| Write and read 200,000 bindings, per binding | 23.3 | 22.8 |
| Switch a conditional dependency | 47.8 | 38.2 |

The matching 5,000-message inbox replay used the same CPU, viewport,
fixtures, and event sequence for Craft, GPUI, and Rune. Each column
reports the median of 100 samples across four fresh processes, with four
warmups per process. Timing ends at CPU scene generation and app settling.

| Inbox interaction | Craft baseline ms | Craft indexed ms | GPUI ms | Rune ms |
|---|---:|---:|---:|---:|
| Open message | 0.244 | 0.255 | 1.001 | 14.581 |
| Enter search query | 2.234 | 2.232 | 1.771 | 3.927 |
| Switch to Starred | 1.778 | 1.829 | 1.043 | 18.733 |
| Scroll six rows | 0.484 | 0.497 | 0.741 | 1.370 |
| Toggle read state | 0.138 | 0.155 | 0.651 | 0.933 |

## Features and coverage

| Feature | Implementation and checks |
|---|---|
| `input`, `derive`, `effect`, `transaction`, `flush`, `set`, `untracked` | yes |
| `keyed`, `insert`, `remove`, `get`, `get_mut`, `iter`, `len`, `keys` | yes (`len`, `keys`: whole reads, as `iter`) |
| `family`, `at` | yes |
| chains: `map`, `filter`, `filter_map`, `inspect`, `sort_by_key`, `unordered`, `skip`, `take`, `rev`; `sum`, `count`, `any`, `all`, `min`, `max`, `first`, `last`, `nth`, `position_of`, `collect` into a `Vec` | yes (`src/chain.rs`) |
| `collect` by key into a collection, `project`, `Draft` (`insert`, `remove`, `reconcile`, `clear`) | yes (`tests/projections.rs`) |
| `changed_since`, `Draft::changed` | yes (`src/log.rs`, `tests/deltas.rs`): a change log made at the first ask (from a rule too), a sink on the collection's write list; a projection commits what it saw when its run returns |
| `sort_by` (a comparator), `fold`, `reduce`, `product` | yes (`sort_by`: a B-tree sorted by a comparator it owns, `src/sort_by.rs`, its one `unsafe` read checked under Miri; folds: a segment tree over the entries, O(log n) a change) |
| `chain.par()` | left out: entries run on one thread, so only the final additions could move to threads (after copying every item): no gain |
| `writable`, `derive_in_place`, `which`, `replace`, `take`, `is_observed` | yes (`tests/cells.rs`): `which` asked outside rules reads the source (no member made); its members nothing reads are reused, as Solid's `createSelector` drops a key's entry with its last listener |
| `recursive_family` | yes (the rule is handed its family's handle) |
| models: `#[derive(Model)]`, `model`, nested `#[model]` fields, `fields` (a model's, an entry's, a writable cell's), `entry` (here `cells_of`: `entry` is a collection's place) | yes (`src/model.rs`, `tests/models.rs`) |
| `lens` (a part of a place by closures) | yes: over any handle `cx` indexes (`Lens`); a model's `Field` handles are its fields' lenses |
| scopes: `scope`, `scope_in`, `on_cleanup`, `this`, dispose | yes |
| scopes: handlers (`handler`, `call`, `has_handler`), `enter`, `is_live`, disposing one effect (`effect` and `on_change` return an `Effect`) | yes (`tests/handlers.rs`) |
| scopes: `alloc`, `alloc_slice`, `alloc_owned` | yes, in fresh contexts (their scopes have lifetimes: the reference is the scope's; freed when it ends). A destructor may run among values already gone, and reach them through a cell in no order that helps, so only a value that borrows nothing of the scope may have one (`alloc_owned`) |
| async: futures as cells, `is_pending`, `latest` | yes (`derive` of a future) |
| async: `task`, `cancel`, `resource`, `reload`, `reset`, `loading`, `catch`, `action`, `cancel_action`, `join_action`, `leave_action`, `optimistic`, `set_optimistic` (only in an action: outside one it panics, nothing would end the write), and Solid 2.0's `affects` (what is pending is declared; `reload` is always quiet) | yes (`src/actions.rs`, `tests/actions.rs`) |
| async: holds (Solid 2.0's transitions): a new question pending at its committed answer, held writes, merged holds revealed together, held effects, `is_pending` probes, quiet `reload`/`reset`, `affects`, `unheld` | yes (`tests/transitions.rs`, differences below) |
| `bindings`, `bindings_around`, `bind`, `bind_boxed`, `unbind` | yes (`src/bindings.rs`, `tests/bindings.rs`): bindings deliver once per flush, after the effects have settled (a binding about to deliver while effects are pending goes back to pending: in its own `apply`, nothing on the effects' path) |
| `trace`, `dependencies`, `__audit` (the `audit` feature), `__census` | yes (`src/inspect.rs`, `tests/inspect.rs`) |
| `ROUND_LIMIT`, `take_diagnostics` | here a flush past its round limit (`DEFAULT_ROUND_LIMIT`, `cx.set_round_limit(n)` for effects that chain many rounds, an animation's) is a bug: it panics in every build, the graph left sound (as Solid's loops throw); nothing is left to report, so no diagnostics |
| `App` (events in, effects out) | yes (`src/app.rs`) |
| Verus models | yes (`verus/`, `verus/check.sh`): the pull (no clean reader of a marked source, kept by writes, check walks and runs; a walk never cleans what it passed), sinks by differences, the value chunks (`locate` as written: every slot a place; a block of 64 in one chunk, on a line), holds (answers read together reveal together); present marks against values (every transition keeps "marked present iff a value", so every `assume_init` read and burial is sound; it found a double free: a cell disposed with its answer held was committed into its slot's next cell), edges and slot reuse (readers and sources agree, the index is one-to-one, no read outlives its slot's key: an insert wakes every reader of the key), folds over maps (the run's total is the members' now), the sorted key index (`place`, `get`, `get_or_insert`, `remove` as written, against a sorted map; every unchecked index in bounds), holds end (with no fetch waiting on a commit, everything commits and nothing stays pending; the first attempt's rule deadlocks), from-scratch consistency and no glitches (a clean cell's value is its value evaluated from scratch over the inputs now, through writes, runs and checks; a run reads one state, so no rule or effect sees old and new values mixed: the diamond), the round limit (at least 1, at most that many rounds, then nothing pending and every dropped effect clean) and binding order (effects first by creation number; a binding delivers only when no effect is pending), `SortedBy`'s comparator pointer (every key points at the live boxed comparator through inserts, removals, moves, drops; inline it would dangle) |

(`__audit` is behind the `audit` feature: it calls each rule a second
time, outside `run`, and compares without keeping. A second call site
keeps the closures from being inlined into `run` (3 to 5% on every
workload), so other builds do not have it. It reports and changes
nothing.)

`Keyed::entry(key)` exposes a place for one entry. `get` and `get_mut`
return `None` while the key is absent. Use `cx.model` for field-level
subscriptions, `cx.poll_ready()` to drive tasks and `cx.__census()` for
diagnostic cell counts.

### Holds (transitions)

A resource asks at the end of each tick its question changed in (an
effect of its own drives it). An answer that lands in `poll_ready` is the
cell's latest (rules read it; its readers run again). It commits with the
other answers of its hold: async cells whose downstreams meet (one
derivation reads both), none still in flight. A hold is let go in the flush
after its last fetch ended, however it ended (an answer, a panic, its
resource's disposal), in one step with the optimistic writes that waited on
it. A
first load (no answer yet) is loading, not a hold. While a hold is open,
an effect over held work (a new question in flight, an answer not
committed, an input that asked) waits and applies once at commit, and a
read outside rules of a cell under it shows its last value. That read is
told apart without a test of its own: outside rules in a context with
async cells, `running` is `OUTA` (not `NONE`), and the read takes the
branch `settle`'s threads take (a `has_async` test there cost 0.7 to 1.1%
on reads). `is_pending` in a rule is a probe (not held, run again when
the verdict may change: any change of what it probes, as Solid's); a
cell never computed is computed for it. `unheld(|cx| ..)` reads past a
hold. A cell first computed while a hold is open reads the committed
answers (it has no last value of its own; as Solid's memos first read
in a transition), and an async cell with no answer yet is a boundary's
fallback.

Differences from Solid by design
- Writes show within their tick (no microtask batching): a read right
  after a write returns it.
- An input is never held: read outside rules, it is its latest write.
  What a host draws comes from cells derived from it, and those are held;
  the input itself is where writes happen, and the code reading it
  outside rules is mostly an event handler reading to write
  (`let n = cx[count]; cx[count] = n + 1`). A held value there would lose
  updates (two clicks in one hold counting once); Solid's answer is
  setter functions (`setCount(c => c + 1)`). It would also need a copy of
  the old value (`T: Clone` on every input) and a test on the input read
  path. To draw an input held, read it through a derived cell
  (`cx.derive(move |cx| cx[user])`).

## Oracles

`cargo test --features oracle` checks the Verus models' invariants on the
real graph (`Cx::__oracle`): no clean cell over a source not clean,
readers and sources agree, each collection's key index one-to-one with
its slots' keys, its order having each entry once, and every clean derived cell its rule's value run again
(`__audit`). `tests/model.rs` calls it at every step (100,000 seeds, and
25,000 with `settle`'s threads: all pass), `tests/async.rs` at rest
(20,000 seeds). A fault planted in `unsubscribe` (a stale reader) fails
at seed 0. Other builds have none of it.

## Not covered

- `dx serve --hot-patch` itself, and a browser: the hot reload rules are
  tested without them, wasm builds in a headless module.
- Threads on wasm.
- A map over a projection: each run of the projection's producer has every
  member of the map looked at again (looked at, not run).
- The first read of a chain takes more stack as it needs it with `std` on
  native targets only. On wasm and in `no_std` builds a chain of many
  thousands of cells, first read from its end, can overflow the stack.
- No proof covers: when a removed key's place may go to another while cells
  still read its fields, the exact sum of floats, first reads of long chains.
- An unsigned `sum` near its type's maximum may overflow midway through an
  update in a debug build, though the total would fit.
- Known faults of async cells and holds, whose design is under review:
  - Under a hold, with no flush between a write and a read outside rules, the
    read may show the new question with the old answer. An effect over a plain
    async cell and its input may be delivered the same value twice when the
    input goes away and back during the hold (over a `resource` it is not).
  - A borrow from a read outside rules may dangle when the hold ends in a
    later read (a question answered at once) before the context is next
    borrowed mutably.
  - `loading` and `try_read` may keep the fallback when the cell that stopped
    comes back to its value another way, and `is_pending` in a rule its answer.
  - `reload` of one resource may lose its last answer while a rule reads it
    with another that has none yet. What `unheld` gives in a rule may depend
    on what was read before.
- An effect that writes what a `which` or `members` chooses by: a later effect
  of the same round that asks it may be told the new input with the old
  answer, and the right one in the next round.
- The rule of a `which` or `members` that panics runs again at each read
  outside rules until it gives a choice.
