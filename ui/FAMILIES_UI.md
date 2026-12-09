# craft_ui on families: components, regions, elements and paint

Status: proposal (2026-12-09), nothing built. It follows
`reactive/FAMILIES.md` (the engine as task families over a block-sparse
relation; §3.6 leaves open "whether component families take the row's
slot", §3.10 lists U2–U4 as waiting on one change of ownership) and
`reactive/planes/FAMILIES.md` (steps A–D, done). Numbers are from
`ui/tests/bench_compare.rs` (the inbox app, scene-flat, release, n = 5,000
rows), unless they say otherwise.

## 1. What a UI is, as a function

Write the app's state as `σ` (inputs and keyed collections). The UI is a
composite function:

```
σ ──view──▶ T (element tree with attributes) ──style──▶ R (resolved style)
  ──layout──▶ B (rectangles) ──paint──▶ P (segments, ink) ──▶ GPU
```

and an incremental UI maintains `P(σ)` under a change `δσ` at a cost that
grows with the size of the change `|δP|`, not with `|T|`. Every stage has
the same mathematical form: a family of values indexed by a key space,
each value a function of a small, statically known neighbourhood:

| Stage | Key space | Value at key `e` reads |
|---|---|---|
| view (an attribute's compute) | `(element, attribute)` | cells and entries (dynamic: a run's trace) |
| style | element | `R(parent(e))`, `style(e)` (broadcast down) |
| layout | element | children's sizes (fold), parent's room (broadcast down), earlier siblings (scan) |
| paint | element | `B(e)`, `R(e)`, children's ink (fold) |

The engine (`craft_planes`) is a build system over exactly such families
(task functions `k -> Task`, dirty/check marks, early cutoff, four edge
shapes). The view stage uses it; the other three stages do not, and the
view stage uses it one node, one scope and one closure per *instance*.

## 2. How craft_ui uses the graph today

One inbox row (`bench_compare.rs:107`) is about 25 elements: a row, an
avatar, five texts, three tags, three buttons and their labels.
Mounting it does, per row:

- a **scope** (`regions.rs`: `scope_raw`) with two inputs (`item`,
  `index`), two handlers (`set`, `place`) and an `Entry`;
- per element, `create_styled` in the element store, a style
  `rule_effect` or a `Themed` registration, and a binding per reactive
  property (`mount.rs`: `cx.bind(families.text, ..)`, `.state_bit`, ...),
  each binding a slot of a binding family but each compute its own boxed
  closure;
- the `which` selector read by each row's `style_with`.

Then the tree is held five times, each copy kept in step with the one
before by diffing or by a queue:

1. the builder tree (`View`, consumed at mount);
2. the element store (`graph::Elements`, a `craft_layout::LayoutTree`, its
   own dirty flags and `touched` list);
3. the scene's collections (`craft_scene::Scene::nodes`, `children`), fed
   by `graph/scene.rs`'s `plan`/`apply` from the store's `touched`;
4. craft_flat's arrays (`scene/src/flat.rs`), fed by the scene's
   `Draft::changed`; rectangles published back into the scene's `bounds`
   and from there into the store (`elements.rs`: `publish`);
5. paint's caches (`graph/frame.rs`: segments, extent, ink, child index),
   dirtied by `take_moved`.

## 3. Where a change costs O(n)

Each benchmark operation names a change of size O(1) or O(n/2); where its
cost exceeds the change:

| Operation (5k) | ms | Change | What scales past the change |
|---|---:|---|---|
| select | 0.30 | 2 rows' background | nothing: `which` marks two members (0682bdb) |
| edit_text | 4.0 | 1 text | nothing large |
| mark_10pct | 31 | 500 rows' font weight | fine: O(changed rows) |
| insert_top | 124 | 1 row, 4,999 rows move down | the region's rediff (all keys, a `Vec`, a `BTreeMap` pass, a patience sort: O(n log n)); every moved row's rectangle republished and its paint recomputed (`move_below` → `MOVED`): O(n · row size) |
| remove | 71 | 1 row, rows below move up | same as insert_top |
| filter | 712 | 2,500 rows mount or unmount | proportional to the change, but the constant: a scope, ~25 elements, ~15 closures and their edges per row, then the same row in four more stores |
| unmount | 228 | 5,000 rows | the same constant, in reverse |

So two separate problems:

- **Rigid motion is not a change of the moved rows.** Inserting at the top
  translates 4,999 rows by one row height. With parent-relative
  rectangles (1f2f655) a row's own value does not change; only its
  offset in its parent does. That offset is a prefix sum over the list's
  extents: a *scan*, one of the three structural shapes FAMILIES.md §3.2
  names for trees. It changes for every later sibling, but as a
  function it is one sum tree update, and everything below a row is
  unchanged. Today both the scene's publish and paint treat each shifted
  row as changed.
- **An instance costs a copy of its template.** Rows are 5,000 copies of
  one template that differ only in their key. Today each copy allocates
  what the template could hold once: closures (boxed, captures cloned),
  scopes, per-element style records, per-element plan entries.

## 4. The model

### 4.1 Instances are keys, templates are families

A region over a keyed selection `S ⊆ K` with a row template of sites
`Σ = {σ₁ … σₘ}` (the elements the row's builder makes, in the order it
makes them) has element keys `K × Σ`. For each site `σ` and each property
`p` that site binds, the values `{ v(k, σ, p) : k ∈ S }` are one family
whose task is the site's compute applied to the key:

```
v(k, σ, p) = f_{σ,p}(cx, k)
```

The site's static structure (parent, children, base style) is the
template's, not stored per row. Its edges come in the engine's shapes:

| Read in a row's compute | Shape | On a write |
|---|---|---|
| `cx[item]` (the row's own entry) | pointwise: member `k` reads entry `k` | the entry's bit, in each site family that reads it |
| `cx[unread_only]`, a theme | broadcast subset | a word OR per 64 rows |
| `current.is(cx, &Some(id))` (`which`) | indexed: a cell whose value is a key | two members: the old key's, the new key's |
| another row's entry | general | as today |

The indexed shape is what `which` built ad hoc (the `WhichTask` settle
hook). In this model it is a fifth edge shape: the edge from a singleton
`c: K` to a family over `K` is the function `k ↦ [c = k]`, and a write
`c: a → b` raises exactly `{a, b}`.

A row's local state (`cx.input` inside the row, the census app's `clicks`)
is an input family over `K`; a row's handler is one closure per site,
called with the key.

### 4.2 The region is a Z-set consumer

A selection is a Z-set over keys with an order: `filter` gives presence,
`sort_by` an order key. The region's rows are `map(template, S)`. Under
a change `δS` (keys in, keys out), FAMILIES.md §3.5's change law gives

```
rows(S ⊕ δS) = rows(S) ⊕ map(template, δS)
```

so the region mounts the keys that came in, unmounts those that went, and
moves nothing else. The order is an order-statistic index (rank of a key
in the selection), which the selection's sort already keeps. The region
reads `Draft::changed` / `changed_since` (step D) instead of the whole
key list.

### 4.3 Layout positions are scans

With rectangles relative to the parent, a stacked list's children have

```
y(cᵢ) = pad + Σ_{j<i} (h(cⱼ) + gap)
```

a prefix sum. A sum tree over the children (a Fenwick tree, FRAMEWORK
§5's measured blocks) gives each `y` in O(log n) and absorbs an insert,
remove or height change in O(log n). What changes for a later sibling is
its *offset*, which nothing below it reads: a row's descendants keep
their rectangles, their resolved styles, their text layout and their paint.
The offset is the one attribute that changes.

### 4.4 Paint is a fold, translation is an action

A subtree's paint `P(e)` is its segments in its own coordinates. Under a
translation `t`, `P(e) ↦ t · P(e)`: a group action, applied by the parent
when it composes (`Place.shift`, today's `translate` segments). So a
rigidly moved row's paint is unchanged and the parent's composition
reads its new offset: O(1) per row, O(rows in view) in all, with the child
index (`prune::window`) choosing which rows are in view.

## 5. The redesign

Five parts, each its own step, each measured before the next. The public
API (`for_each_in`, `text`, `style_with`, `.on`, components) stays.

**R1. Rigid moves are offsets (layout and paint).** Finishes the
relative-coordinates work paused for this note. The scene publishes, per
list, the changed offsets as one range (`from index i, shift by d`)
instead of republishing each later sibling; the element store applies it
to the children's local rectangles without `move_below`; paint keeps each
moved child's segments and ink and recomputes only the parent's
composition (the parent's extent changes by `d`). Expected: insert_top
and remove from ~124 and ~71 ms to the cost of one row plus O(n) offset
writes (the store still holds one rectangle per row: well under 10 ms
at 5k). A sum tree is not needed for this step: a linear pass over the
siblings' offsets is a few µs per thousand.

**R2. Delta regions.** `for_each_in` over a selection takes the
selection's changed keys (`changed_since`) and its order index instead of
`keys(cx) -> Vec<K>`; `counted`, the per-row comparison and `in_order` go
for selections (the plain `for_each` over a rule's `Vec` keeps today's
diff, since a `Vec` has no delta). Expected: O(|δS| log n) for the
region's own work, from an estimated 1–2 ms at 5k (unmeasured) to µs; small for the benchmarks,
but it removes the last O(n) term in select-like updates of big lists.

**R3. One element store.** The element store's columns (parent, children,
layout parameters, text, resolved style, local rectangle) become the
scene's families directly, keyed by a dense element index (`El`'s
number): `plan`/`apply` (copy 3) and the publish back (copy 4's return)
go. This is the ownership change FAMILIES.md §3.10 names for U2–U4: the
reactive root owns the element columns; the store's other readers (focus,
hit testing, accessibility, the harness) read them through `Cx`. Expected:
mount, filter and unmount lose the mirror's share (`plan`/`apply` and
`Flat::apply` show in the filter profile; their share is to be measured).

**R4. Rows as template instances.** The first row a region mounts
records its template: sites, static structure, base styles, and for each
reactive property the site's compute. Later rows of the same template
become members: an element per site (columns, no per-row allocation
beyond the key's slots), a binding per site and property (a slot in the
site's family; the compute is the site's, called with the key), handlers
per site. A row whose structure depends on its data keeps that part in a
nested region (`show`), which is itself a family over the row keys.
What this needs from the builder API: a row's computes must reach their
row through `item` (and its key), not through other captured per-row
values. `EntryRow` already gives `item` as a handle keyed by the row; the
inbox's `let id = *item.key()` captured by value is the case to handle
(the template records it as a function of the key). Rows that break the
rule (captures that differ per row in other ways) fall back to today's
per-row mount, detected by comparing a second instance's closures'
captured bytes to the template's. Expected: filter and unmount from ~712
and ~228 ms toward the cost of setting presence bits and laying out
(estimate 5–10×; the per-row constant is most of today's cost).

**R5. Paint as a family over bounds and style.** Paint's caches become a
family keyed by element over `B`, `R` and the text layout, with the
engine's changed planes in place of `take_moved` and the hand-kept
dirty bits. With R1's offsets, a rigidly moved subtree is not in the
changed plane at all. This is U4.

## 6. Order and gates

| Step | Gate |
|---|---|
| R1 | insert_top and remove at 5k under 10 ms; `tests/scene.rs` and the paint tests equal before and after; the UI suite green on scene-flat |
| R2 | region work for one insert at 50k rows under 50 µs; keyed reconciliation tests (`regions`, `for_each`) green |
| R3 | mount, filter and unmount no slower, and the mirror's instructions gone from their callgrind profiles; the UI suite green on every engine (`CRAFT_LAYOUT=store|flat|scene|scene-flat`) |
| R4 | bytes per inbox row (`tests/memory.rs`) and filter time each down by at least 3×; the audit (`CRAFT_AUDIT=1`) clean |
| R5 | paint instructions for insert_top proportional to rows in view |

R1 first: it is the remaining half of the relative-coordinates work, the
largest benchmark gap after filter, and it needs no new engine shapes.
R4 is the largest change and the largest win; R3 makes it cheaper to
build (one store to instantiate templates into, not four).

## 7. What does not change

- The engine's single-cell path (one input, one derive): templates and
  shapes apply where there are many instances.
- `cx.input`, `derive`, `keyed`, `filter`, `which`, effects and scopes as
  the app sees them.
- craft_flat's solver: R1 changes what it publishes, not how it solves.
