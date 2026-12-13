# The engine as one construct: task families over a block-sparse relation

Status: accepted direction (2026-12-05), §8 decided; step 0 measured (§7a); steps 1, 1b, 1c, 2, 3, 4, 5 and 6 done (§7); U1 done, U2 done (layout pulled on demand, 2026-12-10), U3 in part, U4 waits on the ownership change §3.10 describes, designed in `../ui/docs/design/OWNERSHIP.md` (2026-12-11). Follows PIPELINES.md §3f (consumers as
folds) and DESIGN_LOG 70–71 (change actions). The public API (`cx.input`,
`derive`, `keyed`, `family`, `project`, chains, effects, scopes, tasks)
stays; this redesigns what is under it.

## 1. What the engine already is

Four constructs are in the code today, each found separately:

1. **Rules are reader programs.** The Verus model (`verus/semantics.rs`)
   already states a rule as "given the values read so far, read one more
   cell or finish": the free monad over reads. A run is a path through it
   (its trace); rule 1 (consistent reads) and rule 2 (minimal runs) are
   *verifying traces with early cutoff* in the terms of Mokhov, Mitchell
   and Peyton Jones, "Build systems à la carte" (2018/2020): a build system
   with monadic (dynamic) dependencies, a suspending scheduler (pull,
   recursion) and a dirty-bit rebuilder with equality cutoff.
2. **The store is a function from keys to tasks.** In that paper's terms
   `Tasks k v = k -> Maybe (Task k v)`: one task *function* over a key
   space, inputs being keys with no task. Our key space is every cell,
   every collection entry, every family member and the collection-level
   nodes (`structure`, `changes`). A `family` is literally `k -> Task`, a
   chain's `MapRule` is one closure for every entry (PIPELINES' "one
   closure per collection"), a `project` is one task with many outputs.
3. **Values change by change actions** (DESIGN_LOG 71): overwrite
   (`δ·δ = δ`), leaf sets under union (`Aspects`), Z-set deltas
   (collections, DESIGN_LOG 70), partitions (holds, union-find).
4. **Dependencies are a relation, propagation a semiring product.** The
   push phase computes, from the written set `w`, the set reached through
   the reads relation `R`: `marks' = marks ⊔ R·w` over the lattice
   `Clean < Check < Dirty` (first step `Dirty`, beyond it `Check`). That is
   a sparse matrix-vector product over a (max, min) semiring; collections'
   deltas are the same product over the integers.

## 2. Where the code fights the construct

The engine's unit is the *node* (32 bytes, a `Rule` part of about 48
bytes, a 24-byte edge list each way, 16 bytes an edge pair). Families of
keys are not a unit, so each place where many nodes share a task grew its
own mechanism to avoid paying per node:

| Mechanism | What it is in the construct |
|---|---|
| `LazyEntries` (`touch`, `pending`, `queued`), `Touch` on folds, slot notices | a *pointwise* edge between two families (entry `k` reads source entry `k`), kept as a queue because the graph has no such edge |
| `Graph::maps`, the `MAPPED` bit, `raised_special`, the projection driver | the dirty set of a family, kept as a list beside the per-node marks |
| `Slot::node` (`NO_NODE` until read), `Graph::materialize`, `LAZY` reader | entries that have no node because per-entry nodes cost too much |
| `Keyed::changes`, `structure`, `SATURATED` (DESIGN_LOG 71) | a family-wide edge (every entry to its readers of "anything changed"), rewalked per entry until the shortcut |
| `Family::members` (`BTreeMap<K, Option<Member>>`), `Projection` flags, `absent` cells, `ChangeLog` | per-key bookkeeping of a family, each kind kept its own way |
| `Graph::extra` (`BTreeMap`) | a leaf set that is not an interval |

The Verus models are per mechanism for the same reason (`queue.rs` for the
`filter_map` queue, `scheduler.rs` for marks over subscriber lists).

## 3. The redesign

### 3.1 Families are the unit

A **family** is a key space with one task function (or none, for inputs):

- an `input` or `derive` is a family of one key;
- a `keyed` collection is an input family;
- a chain stage, a `family`, a `project`'s output are derived families;
- an effect is an output family of one.

Storage is per family and by column (SoA), indexed by slot. Sixty-four is
the width of a bit operation, not a unit of memory: nothing allocates 64
slots for a family that has three.

- **Values in chunks that double**: 1, 1, 2, 4, 8, ... slots. A value never
  moves once made (a `family` member is made through `&Cx` while another
  member's value may be borrowed), a slot's chunk and offset are a
  leading-zeros count and a shift (O(1), no search), and the waste is at
  most the slots in use. Presence is a bit plane like the marks.
- **Bit planes**: `presence`, `dirty`, `check`, `changed`, and the three
  hold planes (pending, loading, waiting). A family of up to 16 slots
  packs the four core planes into one `u64`, 16 bits each; at the 17th
  slot they widen to a `u64` per 64 slots each, with a summary word of
  which words are nonzero (the measured-block structure of PIPELINES §3f).
  Either way an operation is one word and a mask. The hold planes exist
  only once a hold does: most families never have one.
- **Sinks' block measures** (a fold's leaf) cover a width chosen by
  measurement, 64 slots to start, 128 or 256 if a sweep says so (as the
  sorted blocks' size was chosen, DESIGN_LOG 69).
- Keys and the key index as today (`BTreeMap`; DESIGN_LOG 71 measured
  sorted blocks and kept it).

A cell is a family of one in this layout: its value, 8 bytes of planes,
its edges. There is one shape, at about today's cost, behind one
interface (§8).

### 3.2 Edges come in shapes

An edge relates a reader family to a source family, in one of four
shapes, each a block of the relation `R`:

| Shape | Meaning | Stored as | Propagating a write |
|---|---|---|---|
| single | one cell reads one cell | today's edge (ids) | raise one node |
| pointwise | entry `k` reads source entry `k` (a `map`, a stage) | one flag on the family pair | the written slot's bit, set in the reader's `dirty` plane |
| broadcast subset | some entries read one cell (`cx[selected] == key` per entry) | a bitset over the reader's slots, words of 64 | `dirty[w] |= subset[w]` per nonzero word: 64 entries an instruction, vectorized |
| general | anything else (an entry reads another entry by key) | per-entry source lists, as today | as today |

A tree adds three structural shapes, whose edges are computed from its
link columns (parent, first child, next sibling) and never stored or
recorded: **fold** (a parent reads its children: content sizes), 
**broadcast down** (children read their parent: room) and **scan** (a child
reads the siblings before it: positions, a sum tree when long). With
virtual members (computed on read, never stored) cut off by a changed
plane, they host layout (`../docs/history/STORAGE.md` §6d).

A run records reads as today (the `Run` cursor over the previous trace);
what changes is where a read lands: a read of the same family's source at
the same key is the pointwise edge (no record), a read of a singleton
sets the entry's bit in that singleton's subset for this family, other
reads go to the general list.

### 3.3 Propagation is the product

`write(source, slots)` raises the readers through each edge block: a bit
per slot for pointwise blocks, a word OR for subsets, today's walk for
single and general edges. The scheduler invariant ("a node that is not
clean has no clean subscriber", `verus/scheduler.rs`) lifts word by word:
OR only raises bits.

### 3.4 Refreshing a whole family

Two kinds of demand:

- **One key** (`cx.get(c, k)`, a mapped entry read by key): as today,
  the entry's own check, its general sources one by one.
- **The family** (a sink, `iter`, `len`, a bag, a fold): refresh the
  family's *source families* first (a short list, deduplicated), which
  resolves every `check` bit at once: a changed source ORs its edge block
  into `dirty`, an unchanged one leaves it; then `check = 0`, and the
  dirty entries run in slot order, a word of bits at a time, contiguous in
  memory. No check stack per entry.

Refreshing a source family that only undemanded entries read runs that
source although no one asked; rule 2 still holds (it runs because
something it read changed), laziness for that source does not. Family
demand applies only where the whole family is demanded anyway (sinks,
iteration), so this is the existing behaviour of `MapRule`'s driver made
general.

A family's dirty words also split with `split_at_mut` across workers,
disjoint by construction: PIPELINES §6 for every family, not only chains.

### 3.5 Change actions are declared

A family's value type carries its change monoid:

- overwrite with equality cutoff (cells, derives, family members);
- leaf sets (models): `Aspects` as a `u64` of leaves for models of at
  most 64 leaves, a word per 64 leaves with a summary word past that.
  The same words as the marks. `Graph::extra` goes;
- Z-set deltas (collections): a reader of a collection may ask for the
  delta (the changed slots, already in the dirty words) instead of the
  whole value. A `project` rule then gets its input's changed keys: the
  derivative, as `Chain::collect` already does.

### 3.6 Chains are families

A chain is a family whose task is its stages fused into one closure
(PIPELINES §3b: stages stay one closure, zero cost; a family boundary
falls only where something materializes). How the parts meet:

| Chain part | In the family model |
|---|---|
| `items.iter()` | the source family's slots, and its changed slots since the chain last ran (its `dirty` words ANDed with the slots that ran and changed): the Z-set delta of PIPELINES §3f, read from bit planes instead of `Touch` notices and `LazyEntries` |
| `map`, `filter`, `filter_map`, `sort_by` stages | fused into the chain family's one task; its value column is today's `Items<(order key, item)>`, presence included (a filtered-out entry is an absent slot) |
| an entry reading an outside cell | the chain family's edge: broadcast (a cell many entries read) or general; today's `materialize` and per-entry nodes go |
| sinks (`Total`, `Folded`, `BestSink`, `OrderSink`) | folds attached to the chain family's value column, fed its delta; their state is over the same slot space and the same 64-slot blocks: `Folded`'s leaf per word is the family's block, bulk rebuild sweeps the family's full blocks, the threshold is a popcount of the changed plane |
| the sink's result | a family of one (a singleton, stored inline), read by `cx[..]` like any cell |
| `collect` | a derived column family keyed by the source's keys (key order) or a bag (unordered): a chain's output is a source for further chains |
| `project`, `family` members | column families too, so chains run over them as over `keyed`: one `Collection` notion, any column family |
| holds of entries | the chain family's hold planes; the driver's hold counts are their popcounts (today `MapRule::holds`) |

The 64-slot block is the one unit underneath: per block a values chunk
(fixed address), bit planes (presence, dirty, check, changed, holds), and
per attached sink its measure (a fold leaf); Fenwick trees and segment
trees index blocks. Marks, values and folds then share cache lines and
sweeps, and a parallel split (§3.4) splits all of them at once.

UI lists meet this directly: a list's rows are a column family, and a
row component's state can be a family over the same slots (instances
keyed by the row's slot), so the edges between rows and their components
are pointwise: a changed row dirties exactly its component's slot with a
bit, and a reordering changes only the order tree. Whether component
families take the row's slot is a question for the UI side (§8).

### 3.7 craft_ui on families: bindings, not effects

craft_ui binds each reactive element property (text, label, style,
value, each state bit, inert, tab stop, anchor, canvas, scroll) with an
effect at mount (`ui/src/rx/mount.rs`): a compute (a boxed closure from
the builder) and an apply that sends a `Command` to the render graph.
Each pays a derived node, an output node, two rule parts, an output
record (sources, cleanups, the boxed apply), the effect's copy of the
value for equality cutoff (the render graph keeps another), a clone of
the captured contexts, and the closure's box: 374 to 490 B and three
allocations, 9 to 15 a row (§7a). The box is one of the three.

The redesign, in order of payoff:

1. **Binding families**, one per property kind: a binding is a slot,
   the element and its compute; the family's task calls the slot's
   compute; delivery is the family's ("set property X of element e"),
   so no apply closure, output node, output record or contexts copy per
   binding. This is the engine's output family (step 1) with craft_ui as
   its first user.
2. **The render graph reads the families' changes**: at the end of a
   transaction each binding family hands over its changed slots in slot
   order (the `changed` plane), as a sink reads a chain's delta, instead
   of a `Command` and a value copy per change; updates batch per kind.
3. **Contexts captured once per scope**, not cloned per binding.
4. **Unboxed computes, measured last**: families keyed by call site
   (`#[track_caller]` and the value type), builders registering a
   compute in its family's column when the element mounts, so a list's
   rows keep their closures side by side and run in one monomorphized
   loop. It costs a more generic builder API and compile time; after (1)
   a box is one allocation the closure's size, so this waits for numbers.
   Component-local inputs (a row's click count) as call-site input
   families likewise.

The public UI API (`text(..)`, `.style(..)`, components), handlers and
the render graph's structure stay.

### 3.8 Two phases: effects, then the projection

Step 1 found why bindings could not simply be ordered among effects. The
pure part of the engine (cells, rules) is order-free: any evaluation order
gives the same values (rule 1). Order enters only where outputs act on the
world, and the two kinds of output act differently:

- **an effect** is any update of the world (ending scopes, writing cells,
  starting work); two effects do not commute, so they run in an order,
  the order they were made in, which stands for the dependencies between
  them the graph does not see (an owner before what it made);
- **a binding** sets one property of one target; two on distinct targets
  commute, the same one twice is once. A round of bindings is a partial
  map from (target, property) to values, the same world in any order.

So a flush has two phases (`Cx::flush`): the effects run until nothing more
changes (holds commit there too), then the projection: binding families
deliver what changed, in any order. A binding whose owner ended it in the
same flush is gone before the projection, so it never re-runs (a list
removing a row). At the round limit the projection still runs, showing
the state the effects left; a delivery writes no cells, so it cannot feed
the loop.

The law that makes it sound: **nothing in the effects' phase reads what
bindings deliver**. A rule that needs the world's answer (a caret placed
on the laid-out text) reads it as an input the frame writes back after
layout, in a later round, as layout bounds are: `Element::caret_places`
writes where the bytes a field asks about are in its laid-out text
(relative to the field's text box, so scrolling changes nothing) into a
cell after each layout that moved them, and the caret, selection and
scroll-follow rules read it (U2, below; first a revision of the text,
`text_revision`, under which the rules read the window). Two
attempts that broke the law and passed tests by accident: bindings first
(a removed row's binding re-ran on the missing entry), and bindings merged
with effects by creation order (a caret effect read the window's text,
which only creation order made current).

`Cx::flush` is public: what a transaction's end does, for writes made
outside one; inside a transaction it does nothing.

### 3.9 Purity, after "Build systems à la carte"

Mokhov, Mitchell and Peyton Jones (JFP 2020) model a build as
`Tasks c k v -> k -> Store i k v -> Store i k v` with
`Task c k v = forall f. c f => (k -> f v) -> f v`. A task cannot choose `f`:
its only way to a value is `fetch`, its only effects those of `c`, so it
is "completely isolated from the world … limiting side effects to those
described by c" (§3.2). Purity is a theorem of the type. Correctness
(§3.6) is our rule 1: inputs unchanged, every other key equal to its task
recomputed from the final store. Order beyond dependencies cannot matter
(§4: any order "that respects their dependencies"); so when order matters,
a dependency is missing from the graph.

Where the engine sits: a suspending scheduler (pull) with verifying traces
and early cutoff (dirty/check marks and equality), Shake's cell of their
Table 2, over monadic tasks (dynamic dependencies, the Verus model's reader
programs). Effects are not tasks: an effect's compute is a task (an output
key), its apply is their "external system", which edits inputs between
builds; a flush's rounds are their iterative computation (§8.5: "a series
of iterative steps", bounded, as Excel's 100 and our `ROUND_LIMIT`).
Bindings are output keys whose store is the render graph, so the
projection is order-free, as §4 predicts for writes of distinct keys.

Their impurities (§8.3), and ours:

| Theirs | Their remedy | Ours |
|---|---|---|
| untracked dependency ("the version of gcc") | make it a key, or mark the task volatile | `caret_at` read the window in a rule; the caret's place is now a layout output the frame writes (`caret_places`), a value in the graph |
| volatility (`RANDBETWEEN`, phony rules): "a special key RealWorld whose value is changed in every build" | a RealWorld key | the animation clock: an input written every settle |
| non-determinism: correct means "belongs to the set of possible results" | weaker correctness, fewer cache hits; wrong results with deep constructive traces (Frankenbuilds, §8.4) | equality cutoff assumes deterministic rules: now a stated requirement, checked by the audit |

Rust cannot give a closure's environment the rank-2 type that makes their
tasks pure: a rule is `Fn(&Cx) -> T` and can reach thread-locals,
`RefCell`s and the window. `&Cx` already forbids writing and creating. The
rest is checked:

- **No world in rules** (craft_ui, debug builds): the window's accessors
  (`graph::with`) assert that no rule is running. A rule that needs the
  world reads a key the frame writes (bounds, caret places, the clock).
- **The audit** (`Cx::__audit`): Definition 3.6 run: every clean derived
  cell, effect compute and binding is recomputed from the current store
  and compared with what it holds. A mismatch is an untracked dependency or
  a non-deterministic rule. craft_ui runs it after each settle in debug
  builds.

**Dependency extraction.** Their `Const` trick (§3.7) lists an applicative
task's dependencies by running it in a functor that records `fetch` and
computes nothing. Our tasks are monadic, whose dependencies only a run can
show, so extraction here records a run:

- `Cx::trace(f)` runs `f` as a probe: its value, and the cells it read,
  without making a node or subscribing to anything (nested rules it brings
  up to date run as usual);
- `Cx::dependencies(&cell)`: what a derived cell read in its last run, its
  verifying trace.

The applicative part of our dependencies is in types, not runs: a chain's
stages say statically that entry `k` reads source entry `k` (the pointwise
shape, §3.2), so a family's static edges come from its chain type, as
theirs come from `Const`. What only a run shows, the per-entry reads of
outside cells, `trace` classifies: reads every slot makes are a broadcast
subset, the rest general (step 1c).

**What the audit found in craft_ui** (2026-12-06, the UI suite in debug
with `CRAFT_AUDIT=1`). With the caret's read declared (`graph::with_keyed`),
no other rule reaches the window; three rule kinds disagreed with their
recomputation:

- `Ui::animated_from` kept its tween in a `Cell` it wrote itself, and took
  its start from an untracked clock: **a rule with hidden state**, a fourth
  impurity their §8.3 does not list (§8.5 puts mutable state outside the
  tasks, with the external system). Now the tween is an input an effect
  sets when the target changes, and the rule is a function of the tween
  and the clock, reading the clock untracked only once landed, when its
  value no longer depends on it.
- `Ui::shared`'s effect read the cross-window store in its compute, and
  advanced a `since` counter there: an untracked read and hidden state.
  Now its compute is the view's change count; the apply (the external
  system) diffs against the store.
- The text field's caret and selection styles: the window's caret
  position, read live, against the field's origin from a bounds cell,
  which the frame updates at most once a frame; after a move they
  disagree for a frame. A fingerprint key cannot fix a live read mixed
  with a snapshot: the geometry must be a value in the graph (§3.10, U2).
  Done (U2): the caret's places are a layout output, written with the
  bounds, and the six tests that disagreed pass the audit.

Tests that count how often their rules run opt out of the audit
(`app::__counts_rule_runs`): its extra run of each rule would count.

### 3.10 craft_ui's element graph in the same graph

craft_ui keeps a second incremental engine: the element graph
(`ui::graph::Graph`, the element tree as `craft_layout::LayoutTree`, with
its own dirty flags, caches as hash maps, stale lists and epochs), fed by a
queue of 16 kinds of `Command`, and a frame pipeline (`pipeline.rs`) that
loops up to 64 passes: focus, reactive, layout, then outputs written back
into cells (`sync_bounds`: bounds, scroll, conditions, text revisions),
and again if any changed. Every layout fact a rule needs makes that round
trip, which is why `text_revision`, `with_keyed` and the guard's exception
exist, and why a fact can be read only as a fingerprint.

../docs/history/FRAMEWORK.md already describes style, layout, geometry and paint as one
attribute grammar over the element tree (§0), with monoid aggregates and
sum trees (§5), and the reactive layer as part of the same model (§14). In
the paper's terms, one store and one task function: the keys are the
cells and the element attributes `(element, attribute)`.

| Now | Unified |
|---|---|
| a binding sends a `Command` | a binding writes an element's input attribute (text, style refinement, a state bit) in that attribute's column family |
| `graph.solve()` in its own phase | layout attributes are derived keys: reading `bounds(el)` or `caret(el, byte)` brings layout up to date if it is dirty |
| `sync_bounds` copies outputs into cells, then another pass | rules read layout attributes, dependencies the graph tracks |
| `text_revision`, `with_keyed` | a caret is a derived attribute of a text node, read purely |
| `rules_cache`, `text_cache`, stale lists, epochs | inherited attributes, with the engine's marks and early cutoff |
| feedback (container queries, scroll-follow, a virtual list measuring) as implicit passes | declared delayed reads (last frame's value), bounded (FRAMEWORK §13.3) |
| the audit covers rules | it covers layout: rule 1 and FRAMEWORK's central theorem (§15.1) are one statement |

What stays: craft_layout's evaluator (static visit orders, ordered plans,
the Pearce–Kelly residue, and their Verus proofs) is a specialized
scheduler for the layout stratum; the unification is of keys, change
propagation and demand, not of that inner loop. The grammar's edges stay
within a node, a parent and child, or two siblings (FRAMEWORK §4.1): the
static, applicative part of its dependencies, so they are edges between
families (pointwise, aggregate), never stored per attribute. Only rules
reading layout facts need per-reader edges.

What it needs: column families (step 1c). Several attributes per element,
for ten thousand elements, as nodes of about 250 bytes each, is out of the
question; as columns with bit-plane marks, with layout's sweep reporting
changed attributes as bits, it is a few bytes an attribute.

**Built (2026-12-06), and what stands in the way of the rest.**

- **U1, as attributes set directly.** A binding family's delivery sets its
  element's attribute (`graph::set(el, Attr::…)`: text and its runs,
  label, value, value text, tab stop, inert, states, state bits, scroll
  target) straight into the element, which is where craft_ui keeps an
  element's properties already (its layout node's context): no command is
  queued for bound properties, and those `Command` variants are gone. When
  the graph is busy the attribute waits in a list applied first at its
  next borrow; across the UI suite that never happens (the projection
  phase runs outside every graph borrow). Columns in the sense of §3.1
  (an attribute's values side by side, by element) would need a dense
  element index (`NodeId` is the layout tree's handle, 32 bytes) and give
  nothing until something sweeps an attribute across elements, which is
  U2's layout.
- **U2, for its gate.** The caret and the selection's ends are layout
  outputs (`Element::caret_places`): the frame computes, after layout, the
  places of the bytes a field asks about (a derived cell of its caret and
  anchor) relative to its text box, and writes them with the bounds; the
  rules read that cell. No rule reads the window (`graph::with_keyed` and
  `context::outside_rule` are gone), and the six caret and selection
  mismatches the audit found are gone.
- **Layout pulled on demand (the rest of U2, and U3's bound), built
  2026-12-10.** No layout read waits for a frame. Without moving the
  tree's ownership, the two owners meet at one seam: `Cx::on_round`, a
  hook the flush calls before each round (the last, empty one included).
  craft_ui's hook (`rx/layout.rs`: `round`) brings layout up to date when
  anything reads it (a tracked output, a windowed list's measured rows, a
  scroll follower), delivers state changes, scroll positions and measured
  heights, and bumps one input (`tree`) when the layout's epoch moved.
  Layout outputs are derived rules: a geometry read depends on `tree`
  and calls `ensure_layout` before it reads, so a rule that reads its
  own bounds sees the bounds of now; an output only a local condition
  decides (hover, focus) depends on its element's state stamp instead,
  and does not lay out. Feedback (a size that follows its own bounds, a
  container query that flips its own width) settles inside the flush, in
  rounds; one that never settles stops at the round limit (64) and the
  frame ends there, the next frame going on from where it stopped.
  `sync_bounds`'s once-a-frame writes are gone; the pipeline's pass loop
  stays as the frame's outer settle, but no output waits on it. Host reads outside a rule (`geometry_reads_inside_writes_do_not_force_layout`)
  still see the last layout. Not built: the tree as the layout's owned
  value and attributes as the families it reads (the ownership change
  above), and U4.

## 4. What goes away

`LazyEntries`, `Touch`, `Graph::maps` and its queue, `MAPPED`,
`raised_special`'s entry branch, `Slot::node` and `NO_NODE`,
`materialize` and the `LAZY` reader, `SATURATED`, per-entry `Rule` parts
for pointwise and broadcast reads, `Graph::extra`, and the separate
`ChangeLog` (the dirty words since a version are the change log). The
`Recompute` trait becomes the family task interface `run(cx, slot)`.

## 5. What to expect (estimates, to be measured per step)

| Case | Today | Family form |
|---|---|---|
| a mapped entry that reads one outside cell | node 32 B, rule part ~48 B, an edge pair 16 B: ~96 B, plus queue entries | one bit in a subset, two mark bits: under 1 B |
| writing a cell read by 10,000 entries (`selected`) | 10,000 subscriber walks and raises | 157 word ORs |
| a batch writing every entry of a collection | a raise and a walk per entry (`SATURATED` now skips the walk) | a bit per entry, the walk once per family |
| a single input read by a single derive | as today | as today (singleton shape) |
| per-key reads of a collection | as today | as today plus one bit test |

The risk is the single-cell path: it must stay where it is
(`10,000 independent bindings` 22 ns/op). The singleton shape is today's
node so that it can.

## 6. Proofs

`verus/semantics.rs` (reader programs, traces, from-scratch consistency)
does not change: it never had nodes, only cells and rules. `scheduler.rs`
generalizes from marks over subscriber lists to marks over bit planes with
the four edge shapes, proving the same invariant. `queue.rs` is replaced by
a lemma that a family refresh leaves no `check` bit and runs exactly the
entries whose sources changed. The change-action law
`f(a ⊕ δ) = f(a) ⊕ f′(a, δ)` is stated once per monoid (overwrite, leaf
sets, Z-sets) and instantiated per consumer.

## 7. Steps, each measured before the next

| # | Step | Gate |
|---|------|------|
| 0 | Memory per entry probe (bytes per mapped entry, per collection entry, per cell) on wasm32 and x86-64 (`per-element-memory` method), and a "shared cell read by 10,000 entries" benchmark | numbers recorded |
| 1 | Output families and craft_ui's binding families (§3.7 (1)), delivered in a projection phase (§3.8); on the current node machinery (a slot is a mapped entry of its family) | done 2026-12-06: a binding in a scope 253 B and 1 allocation (an effect: 562 B, 4); text, label, value, value text, tab stop, inert, state bits, states and scroll position bound; style, canvas, anchor, borrowed text still effects (their targets hold scope references). About 85 B of the 253 is the slot's node and rule part, which step 1c removes (target about 68 B, 52 B unboxed) |
| 1b | The render graph reading binding families' changes (§3.7 (2)), contexts per scope (§3.7 (3)) | done 2026-12-06 for (3): a binding's target carries the contexts it was built under and its family enters them around the compute (`Cx::bindings_around`), so a compute is the builder's box alone, not a second box capturing them. `ui/tests/memory.rs` (x86-64, with step 1c): a bound text 3,816 → 3,759 B an element, a settings row (label, checkbox, switch) 78,513 → 78,064 B. (2) is folded into U1, where a binding writes its attribute's column instead of a `Command`. The measure shows where a row's bytes are: about 78 KB a settings row, the engine's share a few hundred bytes; the rest is craft_ui's element side, U1–U4's subject |
| 1c | Family storage for collections and chain stages: mark and hold bit planes, the item store; `LazyEntries`, `maps`, `MAPPED`, `Slot::node` replaced by the family's dirty words | done 2026-12-06 (DESIGN_LOG 74): slots read without nodes (`SLOT` readers: a rule part, no node), families' queues and source notices as bit planes, `family` members in a doubling column. A binding 251 → 215 B, an entry under `collect` 267 → 144 B, a member 236 → 195 B and 0.17 allocations; chain changes 11–23% faster. Kept: a collection key's node when a rule reads it by key (`Slot::node`; a `collect` entry's is the entry's own, `MAPPED`), since its readers must be marked by that key alone until pointwise edges (step 2) can say so |
| 2 | Edge shapes: pointwise and broadcast subset; the run's read landing by shape | done 2026-12-06 (DESIGN_LOG 75): broadcast subsets (a family's slots reading a cell whole share one edge, made at 8 readers), slot marks as the family's `stale`/`dirty` planes, readers kept by the graph. The write per entry 94 → under 1 instruction (≫5×), the whole shared-cell case 527 → 409 instructions an entry; a single change about 6% more instructions. Pointwise edges stay the source notices (`touched`) and the key-read entries' own nodes (1c): a chain entry reads its source key only when its key is read |
| 3 | Family refresh (§3.4) for sinks, iteration and bags | done 2026-12-06 (DESIGN_LOG 76): a write's walk skips readers already dirty (the family-wide edge walked once per batch, in effect), readerless slots in a row share one placeholder run, subsets' cells refreshed once before the queue. Batch then filtered count −11.5% instructions, batch then sum −6.7%; one change within 1% |
| U1 | Element properties as input families keyed by element: bindings write an attribute's column instead of queueing a `Command` (after 1c–3: columns, edge shapes, family refresh) | done 2026-12-06 as attributes set directly (§3.10, "Built"): no command for bound properties; the busy-graph fallback never taken in the UI suite |
| U2 | Layout outputs as derived families, pulled on demand: `sync_bounds`, the outputs phase and write-back cells go; the caret a derived attribute | gate met 2026-12-06: the caret a layout output (`caret_places`), no window read in a rule, `with_keyed` gone. Pulled on demand 2026-12-10 (§3.10): outputs are derived rules that lay out before they read, through `Cx::on_round`; the tree's ownership is unchanged |
| U3 | Feedback as declared delayed reads, bounded, in place of the 64-pass loop | in part 2026-12-10: feedback settles in the flush's rounds, bounded by its round limit, with no delayed read (the user's choice over declared delays) |
| U4 | Paint as a family over layout outputs; the GPU the one projection | paint's part done 2026-12-10: paint state in each element's own frame, and rows moved alike shift by runs of a child index kept as children change (`../docs/history/FAMILIES_UI.md` §8, P), so insert_top's paint no longer grows with the list (4.85M at 1,000 rows, 4.94M at 5,000). Offsets as sums done the same day through craft_flat's walk, the scene, the store, a scroller's reach and a delta region's row indices (runs of about √n with shared shifts, `craft_planes::runs`): the whole op no longer grows with the list (§8, "P: the whole op") |
| 4 | Change actions: `Aspects` as leaf words, deltas to `project` rules | done 2026-12-06 (DESIGN_LOG 77): `Aspects` one word (bits below leaf 63, a range past it), `Graph::extra` gone; `Draft::changed` gives a `project` rule its source's changed keys: 182 µs → 325 ns for one change of 10,000 |
| 5 | Verus: `scheduler.rs` over bit planes and shapes, the family refresh lemma, the change-action laws | done 2026-12-06 (DESIGN_LOG 78): `verus/planes.rs` (planes and subsets keep the invariant; a refresh leaves no bit and runs exactly the dirty or changed slots), `verus/aspects.rs` (leaf-set laws), in `check.sh` |
| 6 | Parallel family refresh behind a feature (`split_at_mut` over dirty words) | done 2026-12-06 for group consumers (DESIGN_LOG 79): `chain.par()` with feature `parallel` sweeps rebuilds by slot ranges across threads, merged by `Additive::merge`; a chunked test executor checks the merge in the fuzzers. Entries that read the graph stay on one thread (they need PIPELINES §6's two-phase read log) |

## 7a. Step 0: measured (2026-12-05)

**Memory** (`tests/memory.rs`: live heap bytes per thing, counting
allocator, 4,100 and 8,200 things; x86-64 / wasm32):

| Thing | x86-64 | wasm32 | Allocations |
|---|---:|---:|---:|
| input `u64` | 54 B | 54 B | 0 (arena) |
| derive reading one input, less the input | 125 B | 111 B | 0 |
| effect reading one input, less the input | 490 B | 374 B | 3 |
| keyed entry `u32 → u64`, unread | 68 B | 65 B | 0.17 |
| keyed entry read by key in a derive (entry and derive) | 247 B | 214 B | 0.17 |
| keyed entry under `map + sum` | 144 B | 141 B | 0.17 |
| the same, each entry reading one outside cell | 247 B | 230 B | 0.17 |
| keyed entry under `map + collect` | 267 B | 248 B | 0.33 |
| keyed entry under `sort_by_key + first` | 197 B | 194 B | 0.19 |
| `family` member `u32 → u64`, read | 236 B | 172 B | 2.17 |

An entry reading an outside cell costs about 90 B more than one that
does not (its node, rule part and edges): the broadcast subset edge
(§3.2) makes that a bit. A family member is 172 to 236 B and two
allocations (§8 decision 2). An effect is the costliest thing in the
engine: 374 to 490 B and three allocations.

**Census** (`ui/tests/census.rs`: live nodes of a craft_ui app, derived
cells grouped by their rule's type). A list row with a text and two
buttons makes about 25 nodes: 6 inputs (its click count, read entries),
9 outputs and 10 derived cells, 9 of those the outputs' computes. A
settings row (label, checkbox, switch): 7 inputs, 15 outputs, 19
derived. Every derived cell is in a group of 64 or more of the same
type. So:

- **Effects are what a UI is made of**: craft_ui binds each element
  property (text, style, a state) with an effect, 9 to 15 per row, about
  3.4 to 7 KB a row at the measured effect cost (wasm32). They are the
  first family to build, not collections: an *output family*, one per
  binding kind across a component's instances (§3.6).
- Grouping by rule type works as the family key: the effect computes'
  closures are boxed (`Box<dyn Fn>`), so the census groups them by output
  type, which is coarser than the code; a family key must be the closure
  type, before boxing.

**Benchmarks** (`examples/bench.rs`, per reader, one cell written then
everything read):

| Readers of one cell | ns per reader |
|---|---:|
| 10,000 chain entries (`map` reading it, then `sum`) | 32 |
| 10,000 `family` members (a rule sums them) | 56 |
| 10,000 effects (one transaction) | 37 |

Also found: `family` members read only from outside rules are collected
at the end of each transaction and made again at the next read, 4 µs a
member; members a rule reads stay.

These set step 1's order: effects (output families) first, then
collections and chain stages, then `family`.

## 8. Decisions (2026-12-05, user: "go with your recommendations")

1. **Everything is addressed as `(family, slot)`, small families narrow**:
   up to 16 slots, the core planes share one `u64` in the family's header
   and values sit in chunks sized to the slots (§3.1), so a cell is a
   family of one at about today's cost; one interface, one model. Whether cells group into families by creation
   site (`#[track_caller]` and value type: the same signal across a
   component's instances) is measured in step 0 before it is built.
2. **`family` members are a column**, values in doubling chunks that
   never move (user, 2026-12-05: not fixed 64-slot chunks, which would
   allocate 64 values for a family of three): a member is made on first
   read through `&Cx` while another member's value may be borrowed, so a
   value's address is fixed for its life. About
   3 to 4 times less memory a member than a node, box and rule each
   (estimate from type sizes, measured in step 0), no allocation a member,
   one slot machinery with collections and chains.
3. **64 is a word, not a size** (user, same day): bit operations work on
   words of 64; values, planes of small families and sinks' measures are
   sized by use or by measurement.
4. Open: whether one-key demand ever refreshes a whole family (when most
   entries are dirty anyway), as the bulk threshold does for sinks; and
   whether UI component families take their row's slot (§3.6).
