# Changelog

Versions follow [Cargo's rules](https://doc.rust-lang.org/cargo/reference/semver.html):
at 0.x a new minor version may break code. `craft_planes::host` and
`craft_planes::hot` may change in any release and are not listed.

## 0.2.0 (unreleased)

### To change in your code

- **`incremental()` is `incremental_iter()`** on a collection, a family and a
  scoped collection: it is what `iter` is, kept up to date.
- **A handle whose cell has ended panics when used** in a default context,
  also once its place went to another cell. An input's or an entry's used to
  read the old value, or the next owner's. The same goes for a removed entry's
  field cells. Ask with `cx.is_alive(h)`.
- **A key added again comes last.** `cx.iter`, `cx.keys` and `cx.map_iter` go
  over entries in the order they were added, also after removals. A key
  removed and added again now comes after the others, not at its old place. A
  key that a rule looked for before it was there counts from its insertion.
- **A fold's order is not `iter`'s.** `fold` and `reduce` go by place, and a
  new key may take the place of one removed. Give them an operation that is
  the same in any order, as their docs ask; use a sorted chain otherwise.
- **`filter` and `filter_map` after `skip` or `take` choose among the window's
  items**, as an `Iterator`'s: `take(3).filter(p)` is those of the first three
  that `p` holds for. They were applied before the window, and gave the first
  three that `p` holds for: write `filter(p).take(3)` for that. The closures
  are called for the entries outside the window too.
- **An edit sent through a `Writer` that panics no longer drops those sent
  after it.** All are applied, what they reach is delivered, and the first
  panic is raised at the end of the `flush` or `receive`.
- **`take(n).rev()` turns the window around.** It gave the other end of the
  list.
- **A panicking effect no longer stops the others.** They are delivered, and
  the first panic is raised at the end of the flush. A panicking cleanup
  likewise: its scope ends first.
- **A scope whose build panics ends**, cleanups and all. Its effects went on
  before, with no handle to end them by.
- **An effect that failed is not told the same value again** once it works:
  it hears of changes alone, as ever. It was told once more.
- **A rule whose source panics runs**, and meets the panic where it reads the
  source. One with a `catch_unwind` round the read now catches it every time,
  not in its first run only.
- **`cells_of` a key without an entry** gives cells that are refused once
  another key takes the place, unless something reads them.
- **Handles are equal when they name the same cell**, not when they had the
  same place. So are scopes and handlers: those of two contexts are never equal.
- **`cx.call` checks the event's type**: a handler called by another context's
  id, with an event that is not its own, does not run and answers `false`.
- **A disposed scope drops its inputs' values at once**, not when their
  places are used again.
- **`cx.this()` takes `&mut cx` in a fresh context**, which a rule has not: one
  read from a scope inside its own was given that scope's name typed as its
  own's, and what was made by it could be read after its end. To end the
  scope being built, `let this = cx.this().unwrap(); cx.dispose(this);`.
  craft_ui's `Ui::this` takes `&mut cx` too.
- **craft_ui's `PlaceMut::direct_input` is gone**, hidden and called by
  nothing: it read a place without a context, so after it was freed too.
- **The `deliver` of a host's `bindings` and `site` takes `&Cx`**: the flush runs
  it from the root, so what it made there outlived what it borrowed.
- **`cx.alloc` takes no value with a destructor**: one could read, through a
  cell, a value of the scope freed before it. `cx.alloc_owned` takes those that
  borrow nothing of the scope (a `String`, a `RefCell<Vec<u32>>`, an `Rc`),
  `cx.alloc_slice` a `Vec` of handles; put any other in an `input`, or keep
  the part with the destructor apart.
- **`cx.changed_since` answers `None`** (start afresh) after many removals, as
  it did after many changes.
- **`flush_in` computes what effects read**, not every cell, and may deliver
  an unchanged value again where the first delivery was cut short.
- **Moved to `craft_planes::host`**: `Bindings`, `Binding`, `SharedCompute`,
  `Fenced`, `RowTable`, `Site`, `Measured`, `Ranked`, `runs`,
  `PersistentSet`, `Splice`, `SpliceLog`, `Order`, `apply_splices`,
  `RequestPhase`. `Agg` and `Pick` are private.
- **`std` depends on `stacker`**, on native targets.

### New

- `Fresh<'r, 's, 'p, A>`: `A`, `()` unless a host says otherwise, is what the
  context's closures run within (craft_ui: the values provided where each was
  made). Code that names `Fresh<'r, 's, 'p>` stays as it is.
- `group_by`: a fold for each group, kept up to date by what changed.
- `filter`, `sort_by_key`, `take`, `collect` and the other stages on a map's
  `incremental_iter()`.
- `cx.catch_cycle`: a loop in the data as an `Err` rather than a panic. The
  panic names the rules on the loop.
- `cx.forget_when_unread` and `cx.forget_unread`: families keep only the
  members something reads.
- `cx.settle_for(&pool, cells)`: settle what these cells need.
- `Scope: Eq`: whether two name the same scope.
- `cx.at_root`: make a cell that outlives the scope being built. Not in a
  host's fresh contexts (craft_ui's `Ctx`): their roots share a lifetime, so a
  cell of one window's could be read in another's.
- `cx.is_alive`, and `cx.cell_of` to name one key's cell for `explain`,
  `is_observed` and `on_change`.
- First reads of chains of any length on native targets with `std`.

### Fixed

Memory:

- A scope that ended left its families' and collections' tables, inputs'
  values and change logs behind.
- A collection kept a place for every key it ever had, and iterated over them.
- A `Writer` that outlived its context kept every edit sent to it.
- Cancelled actions left a record each while a reload was in flight.
- A thread that called `settle` and ended left the lists it had computed with.
- Each panic in a sink, a fold over a map, an effect or an async cell lost the
  memory of the value it had.
- Each finished task and action left its cleanup in the scope that started it.
- A chain stayed subscribed to every cell its entries ever named, and kept
  their families' members.
- A context one of whose cleanups panicked released nothing.

Memory safety:

- A map's rule that asked its own collection for a missing key was undefined
  behaviour once the collection had about a hundred keys.
- `h.get()` in a future could read an answer that had landed and was not
  committed, from uninitialized memory.
- `settle` and `flush_in` raced on rules that read cells still loading.
- Under Miri: aliasing in `settle`, in models' fields and entries, and in
  futures that borrow their own locals.
- Values dropped twice, or read after a drop, when a destructor, a `clone`, a
  comparison or a rule panicked midway.
- A key whose `Ord` lies or panics could break the index of a collection.
- `cx.depend_on` took a field of another context, and read out of bounds.
- A rule run by `settle_in` or `flush_in` that settled a context of its own
  read out of bounds.

Wrong values:

- `sum()` over floats kept rounding errors, and stayed `NaN` or infinite after
  such an item left. It is now a sum of the entries there are, though not
  always added in the same order, so its last digits may differ.
- Chains whose stages read other cells, and chains cut short by a panic,
  could keep an old item.
- A field's reader missed a second write of its whole entry in one
  transaction. A family read whole missed a member whose first run failed.
- Holds: an answer that ended its hold outside `poll_ready` never showed; an
  effect could see a new input with an old answer; a reload in flight hid the
  next question's pending state.
- Actions: an optimistic write stayed for ever if its reloaded resource was
  disposed or its fetch panicked. `cx.reset` could bump an unrelated input.
- A panic in a `clone` or a comparison lost that change for good.
- A rule that ran again because of a cell it read, and panicked, could throw
  an index out of bounds in place of its own payload.
- An `on_change` whose cell went before the next flush watched the cell that
  took its place.
- Under a hold, `settle_in` and `flush_in` showed the new question with the
  old answer. A cell, effect or answer could wait for a fetch it no longer had
  to do with, for ever if that never ended.
- A `which` or `members` whose rule panicked made every read of other cells,
  and every flush, panic.
- A rule that made a family's member or started an async cell could stay at an
  old value.
- `is_pending` of a cell not run yet said yes to one that answers at once.
- A handler that panicked never ran again.
- A sum, count or other fold of a chain whose stages read a cell untracked
  went wrong when an entry changed after that cell had.
- A `which` or `members` whose choice asks another one sees it move. A write
  over a `writable` that asks one was lost when the choice had just moved, and
  `latest`, `is_fetching`, `reload` and `reset` went by the old choice.
- A `SharedCompute` handle kept past `unshare` named the compute made next in
  its place.
- `add_row` left a row behind when `reads` panicked.
- A component was not woken when an edit sent through a `Writer` changed a cell
  it first read inside another cell's `read`.

Waiting for ever:

- `SharedCx` and `SyncStore` read inside their own `read`. That works now, and
  a use that cannot (any inside a `write`, a `write` inside a `read`, either
  in a rule `settle` runs) panics and says what to do.
- A `SyncStore` written on one thread while a component read it on another.
- `settle` with two choices of `which` or `members` that move each other.

Speed:

- `flush_in` went round 100,000 times and panicked while an effect waited for
  its first answer. An async cell waiting on another ran about 1,000 times for
  each `poll_ready`.
- `settle` could take several times as long as plain reads on cheap rules
  that wait on each other. It now measures first and stays on the calling
  thread there.
- Quadratic: ending many effects, children or cells one by one. Cubic: many
  resources landing one by one.
- Quadratic: a panic through a deep chain of rules, and many effects failing
  in one flush.
- `settle` and `flush_in` waited for ever on a loop in the data, and a stale
  chain of many thousands of cells overflowed a thread's stack.
- A write to a collection cost every cell its chain's stages read.

Diagnostics:

- `cx.__census` counted ended cells, a trace counted a cell twice, and some
  kinds of cell lacked the line that made them.

The checks behind these fixes cost most operations 5 to 13% more
instructions than 0.1.0.

## 0.1.0

The engine as craft_ui used it, never published.
