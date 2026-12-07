# craft_planes: craft_reactive's model on families, planes and columns

A prototype (2026-12-06) of the "pure" representation discussed for
craft_reactive: no node per cell. Same semantics as craft_reactive (lazy
pull through clean/check/dirty, equality cutoff, dynamic dependencies,
effects delivered at a transaction's end or `flush`), checked against it.

## The representation

- **Families by type.** All `cx.input::<T>` cells are slots of one family
  per `T`; all `cx.derive(f)` of one closure type, one family whose column
  holds each instance's closure (its captures) and value; effects alike. A
  `family` and a `keyed` collection are a family each. No node, no rule
  part, no boxed closure per cell.
- **Marks are planes**, interleaved per block of 64 slots (`[u64; 8]`):
  dirty, check, computing, present, pending, deliver, general. A slot's
  marks share a cache line.
- **Edges.** A slot's readers are one word: a reader in place, or an index
  of a list of (reader family, slots), the slots a plane past three: a
  write reaches a family's readers a word of 64 at a time. A slot's sources
  likewise. Reads are deduplicated in the run (no stamps), on one shared
  stack of reads.
- **Values.** Derived values in chunks that never move (written while
  others are borrowed); inputs in a `Vec` (written only through
  `&mut Cx`); `state` cells packed by rank in blocks of 64, a cell at its
  default costing its bit.
- **Chains.** `iter().map(f).sum()` is one sink: the map is virtual (never
  stored), the sink applies each changed entry's difference once (the first
  value before, the current one), and folds again only when a cell its map
  reads changed.
- **The pull is iterative**: a check walks an explicit stack, runs go
  upward, each reading only fresh values.

## Threads and Dioxus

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
  with another context panics instead of reading another's slots.
- **Effects run in creation order**, across families: each effect (and
  watcher) has a creation number; a flush round gathers the pending ones
  and delivers them in that order (one family needs no sort; several, a
  stable sort merging their runs). Effects an apply makes pending go to
  the next round. The differential test compares the delivery order with
  craft_reactive's, with effects of two closure types made interleaved.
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
  write on any thread wakes its readers. `tests/dioxus.rs` checks both on
  a `VirtualDom`.

## Writing the value a cell already has

`cx[h] = v` is the standard write, and it hands out `&mut T` before the
value is written: the old value is gone by the time the new one exists, so
it cannot be compared there. It can be compared later, if the old value is
kept somewhere — without a clone:

- **`Copy + PartialEq` values** (numbers, flags, enums, small plain
  structs): `cx[h]` keeps the old value by a copy of its bits (a `Copy`
  type owns nothing, so that is the whole value), marks the input `MAYBE`
  and lists it; it marks no reader. The next pull (a derived read, a
  family read, a flush) settles the list first: each listed input whose
  value differs from the one kept marks its readers as a write would; one
  back at its old value marks nothing. Rules run only inside a pull, so no
  reader runs while an input is undecided, and every reader saw the value
  kept. An input with no readers keeps nothing. Writes there and back
  before a pull (`cx[a] += 1; cx[a] -= 1;`) are no change.
- **Other values** (`String`, `Vec`, anything owning memory): every write
  through `cx[h]` is a change, as in craft_reactive. Keeping the old value
  would need a clone (a copy of its bits would share its heap, and an
  in-place edit like `push` changes the heap, not the bits); comparing raw
  bytes reads padding (undefined behaviour) and misses in-place edits; a
  hash cannot prove two values equal. `cx.set(h, v)` compares the new value
  with the one there, for any `PartialEq` value.

The choice is per type, made by specialization (`#![feature(specialization)]`
on the nightly craft_reactive already uses): `cx[h] = v` needs no other
form.

Measured, one input with one derived reader (ns per write and read):

| | craft_reactive | before | now |
|---|---:|---:|---:|
| the same value, `cx[h] = v` | 20.5 | 17.7 | 8.8 |
| a new value, `cx[h] = v` | 21.3 | 18.0 | 24.7 |
| the same value, `cx.set` | | 2.3 | 2.3 |

A new value pays the copy, the list and the comparison (about 6 ns); a
same value saves the reader's run and everything after it (an effect's or
a Dioxus component's wake included). Two dead ends on the way: comparing
when a reader is checked (marking readers check at the write) cost more
than rerunning a cheap rule, and settled inputs must be decided before any
rule reads them, or a new reader could depend on a value the kept one
does not match (the differential test found it).

## Checks

- `tests/differential.rs`: random graphs (inputs, derived cells with
  dynamic dependencies, effects, a collection with a mapped sum and key
  reads, a family) and random writes, on both engines: every value and
  every effect's deliveries equal. 100,000 seeds (`SEEDS=`). Under Miri, the two aliasing errors it found are fixed (raw chunk and column pointers); a clean full Miri run is not confirmed yet (slow: it interprets both engines).
- `tests/threads.rs`: a `Cx<Shared>` with rules and an effect moves to
  another thread and keeps working; a handle of another context panics.
  The crate docs' `compile_fail` examples: a `Cx<Shared>` rejects an `Rc`,
  in a rule and inside an effect.
- `tests/dioxus.rs` (`--features dioxus`): the bridge, above.
- `tests/memory.rs`, `examples/compare.rs`: the numbers below.

## Results (x86-64, release)

Memory, live heap bytes per thing:

| | craft_reactive | craft_planes | |
|---|---:|---:|---:|
| input u64 | 54.1 | 34.0 | 1.6x |
| derive over one input (with it) | 179.5 | 99.9 | 1.8x |
| effect over one input (with it) | 544.0, 3 allocations | 99.9, 0 | 5.4x |
| bool flag at its default | 54.1 | 19.0 | 2.8x |
| keyed entry, unread | 67.6 | 61.6 | 1.1x |
| keyed entry read by key in a derive | 247.1 | 159.5 | 1.5x |
| keyed entry under map + sum | 142.2 | 61.6 | 2.3x |
| the same, the map reading a cell | 199.8 | 61.6 | 3.2x |
| family member (read) | 194.8 | 77.9 | 2.5x |

Speed, ns per op (best of five), craft_reactive's bench workloads:

| | craft_reactive | craft_planes | |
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

## Not covered

What craft_reactive has and this does not: scopes and disposal (members,
cells and effects live as long as the root), `project`, `filter_map`,
`collect`, sorting, models and field-precise aspects, writable derived
cells, async (holds, resources), bindings, the audit, Verus models. A rule
that reads a missing key or iterates a collection stays a reader of the
whole collection (more runs than needed, values still right). Delivery
order is by family and slot, not creation.
