# craft_planes on families (FAMILIES.md of craft_reactive, here)

Status: plan (2026-12-07); steps A, B and C (over collections) done; D for
sinks into cells and collections. The construct is
craft_reactive's `FAMILIES.md` (accepted 2026-12-05): the store is a
function from keys to tasks ("Build systems à la carte"); a **family** is a
key space with one task function (or none, for inputs), values in a
column, marks in bit planes, and edges in shapes. Every primitive is a
family; a dependency may be on a member or on the family as a whole.

Constraint (user, 2026-12-07): no performance lost; zero-cost abstractions
(generics monomorphized, no new checks on the hot paths). Each step is
measured (callgrind instruction counts on `examples/profile.rs`, the
`compare` and `parallel` benches) before the next.

## What craft_planes already has of it

| craft_planes today | In the family model |
|---|---|
| `Fam`: marks (planes per 64 slots), readers/sources words, overflow lists, a typed column behind `dyn Ops` | the family record |
| families by type: every `derive` of one closure type is one family, each slot its closure's captures | a derived family whose task is `slot -> rules[slot](cx)` |
| `family(f)`: one closure, keys made by reads | a derived family whose task is `key -> f(cx, key)`, its key space open |
| `keyed`: keys, values, presence | an input family over a key space |
| a slot's readers past three: `(family, Set::Big(plane))`, raised a word at a time | the broadcast-subset edge (selectors: many members reading one cell) |
| `whole`: rules that read a missing key or iterated, and sums; registered once, never removed | a family-level edge, kept by hand (step A: a proxy cell) |
| `incremental().map(f).sum()`: a sink noting entries' old values | a fold over a family (a chain as a family: step D) |

## What is missing, as steps

**A. The family as a source (group dependency). Done.** A rule may depend
on a family as a whole: `depend_on(f)`, iterating it, reading a missing
key. Semantics, one rule for every family: a whole reader runs again when
the family's membership changes (an entry inserted or removed, a member
made by another's read, a family emptied) or a member's value changes.

As built: the family as a whole is a cell, its **proxy** (a slot of one
`Whole` family per graph, `Fam::proxy` its slot, in the record's padding).
A family's proxy reads every member, an ordinary edge each (one more when a
member is made); a collection's reads nothing, and its writes raise it
(the `notify` list it shares with sums). Its run records its members again,
each brought up to date (whole demand, §3.4; a member disposed is dropped),
and is a change: it runs only when raised to dirty. So a whole read is an
ordinary read of a cell: reconciled, cut by `untrack`, recorded on
`settle`'s threads, with nothing on the hot paths. A first attempt (the
source `id(f, WHOLE)` with watchers raised from the raise path, a check
that refreshed the family) cost 1–8% instructions; the proxy costs within
0.1% on every profile workload.

**B. One derived family type. Done.** `DerivedCol<S, V, T>`: a key space
`S` (`Slots`: nothing but the place; `Keys<K>`: a sorted index and the
keys in chunks), values, a task `T` (`PerSlot<F>`: each slot's closure;
`PerKey<F>`: one closure given the key). `derive` is `Slots` × `PerSlot`,
`family` is `Keys` × `PerKey`; `release`, `free` and `clear` are written
once. `repr(C)` with space and values first, so `at` reads any family as
`Members<K, V>` (the task left out). Monomorphized: instruction counts
within 0.03% of the two columns apart. A collection's storage
(`KeyedData`: keys in a `Vec`) stays apart for now: an input family, no
task; C gives it a derived family over its key space.

**C. Families over families (the pointwise edge). Done.**
`cx.map(keyed, f)`: a derived family (`DerivedCol<Over<K, V>, W,
PerEntry<F>>`) whose key space is its source's, member `s` computing from
entry `s`. The edge is one entry, `id(map, WHOLE)`, on the collection's
`notify` list (with its sums and proxy): a write to entry `s` raises
member `s`, if made. Members are made at reads (a disposed map works on,
empty); a member of an entry gone runs as a change without `f` (its
readers see the entry missing). Group reads (`map_iter`, `depend_on`) read
the collection's proxy and each member. Nothing on other paths: the
`present` hook is a constant for the other spaces. One `cx.map(source, f)`
for every source (`MapSource`):
- a projection: a `ProjectedMap` (a handle type of its own: its reads
  bring the producer up to date first, a constant, so a plain map's reads
  test nothing; a test on the read path cost `map_get` 3 instructions,
  0.45% on `mapwrite`). Its members read the producer first (`Over<K, V,
  P>`, `P` a constant), an edge: a check walks through it;
- a map: a map over the same collection, member `s` reading the source's
  member `s` (an ordinary edge: a map's slots are not written, they run);
- a family: a family, member `k` reading the source's member `k`.
`tests/model.rs` reads each (100,000 seeds).

**D. Chains as families.** `incremental().map(f).sum()` becomes a fold over a
family (C's map, or the collection), its delta the family's changed slots;
`collect`, sorting and `project` follow as families.

Done for sinks into cells (`src/chain.rs`): one fold column,
`FoldCol<K, V, Stage, Agg>`, for `sum`, `count`, `any`, `all`, `min`,
`max` and the ordered picks (`first`, `last`, `nth`, `position_of`,
`collect` of a window); stages composed per entry (`Stage::apply` hands
the item by reference to the sink: no clone for an unmapped chain). Over
the collection, delta by the noted entries (as the sum before it: 4.7%
fewer instructions). Collections as outputs too (`src/project.rs`): `project` and
`collect` by key, a collection whose producer is the next family's cell,
its reads fetching the producer first (a constant for plain collections).
Folds over a map (`src/map_fold.rs`): `map.incremental()` and the sinks `sum`,
`count`, `min`, `max`, `fold`, `reduce`, `product` over the members'
values. The fold reads every member and the collection whole, keeps a copy
of each member's value as folded, and on a run brings every member up to
date and applies the differences of those that changed. So `f` reruns only
for the members a change reaches and the aggregate does only their work;
what remains is a pass of cheap checks over the members (a reader of n
members is checked member by member). Measured (`mapfold` against
`mapsum`, a rule summing `map_iter`: 10,000 entries, one of 100 weights
changing): 190.5M against 143.8M instructions. For a cheap aggregate the
rule wins: both bring every member up to date, and the fold also compares
each with its copy (about 81 instructions a member against 61). The fold
pays where the aggregate is costly (a `fold`/`reduce` with an expensive
`op`, a large `min`/`max` tree rebuilt by the rule). An earlier figure
here (198.1M for the rule) was from a `map_iter` whose per-member
closure had stopped being inlined once it took any map handle (step C):
6.6% on `map`; it is a named iterator with its own `fold` now.
O(changed) without the pass needs the fold told which member changed, and
both places tried cost elsewhere: a hook in a member's run (maps 1.3 to
2%), a call where readers are marked (0.7% on every workload). Maps over projections: step C.

Two bugs found on the way, both fixed: on `settle`'s threads a member of
an entry gone cleared its own mark from the thread, then the block marked
it present again (now a conflict: it runs on the graph's thread); and a
member of an entry gone kept its value, so the entry coming back with an
equal value was no change (now it drops its value).

Not here: models with per-field changes (craft_reactive's aspects), holds
across async cells.
