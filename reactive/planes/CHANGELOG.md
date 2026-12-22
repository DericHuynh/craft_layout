# Changelog

Versions follow [Cargo's rules](https://doc.rust-lang.org/cargo/reference/semver.html):
at 0.x a new minor version may break code. `craft_planes::host` and
`craft_planes::hot` may change in any release and are not listed.

## 0.2.0 (unreleased)

### To change in your code

- **A handle whose cell has ended panics when used** in a default context,
  also once its place went to another cell. An input's or an entry's used to
  read the old value, or the next owner's. The same goes for a removed entry's
  field cells. Ask with `cx.is_alive(h)`.
- **Collections iterate by place.** A new key takes a removed key's place, so
  after a removal `cx.iter` is no longer in the order keys were added. Use
  `cx.keys_in_order` or a sorted chain where order matters.
- **`filter` and `filter_map` after `skip` or `take` panic.** They gave wrong
  windows. Filter first. (After `rev` they work.)
- **`take(n).rev()` turns the window around.** It gave the other end of the
  list.
- **A panicking effect no longer stops the others.** They are delivered, and
  the first panic is raised at the end of the flush. A panicking cleanup
  likewise: its scope ends first.
- **A disposed scope drops its inputs' values at once**, not when their
  places are used again.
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

- `group_by`: a fold for each group, kept up to date by what changed.
- `filter`, `sort_by_key`, `take`, `collect` and the other stages on a map's
  `incremental()`.
- `cx.catch_cycle`: a loop in the data as an `Err` rather than a panic. The
  panic names the rules on the loop.
- `cx.forget_when_unread` and `cx.forget_unread`: families keep only the
  members something reads.
- `cx.settle_for(&pool, cells)`: settle what these cells need.
- `cx.at_root`: make a cell that outlives the scope being built.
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

Memory safety:

- `h.get()` in a future could read an answer that had landed and was not
  committed, from uninitialized memory.
- `settle` and `flush_in` raced on rules that read cells still loading.
- Under Miri: aliasing in `settle`, in models' fields and entries, and in
  futures that borrow their own locals.
- Values dropped twice, or read after a drop, when a destructor, a `clone`, a
  comparison or a rule panicked midway.
- A key whose `Ord` lies or panics could break the index of a collection.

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

Speed:

- `flush_in` went round 100,000 times and panicked while an effect waited for
  its first answer. An async cell waiting on another ran about 1,000 times for
  each `poll_ready`.
- `settle` could take several times as long as plain reads on cheap rules
  that wait on each other. It now measures first and stays on the calling
  thread there.
- Quadratic: ending many effects, children or cells one by one. Cubic: many
  resources landing one by one.
- A write to a collection cost every cell its chain's stages read.

Diagnostics:

- `cx.__census` counted ended cells, a trace counted a cell twice, and some
  kinds of cell lacked the line that made them.

The checks behind these fixes cost most operations 4 to 12% more
instructions than 0.1.0.

## 0.1.0

The engine as craft_ui used it, never published.
