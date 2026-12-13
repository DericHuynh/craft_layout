# craft_ui on families: components, regions, elements and paint

> **Historical.** The staged move of components, regions, elements and paint onto families (G, S, L built; P, R in part). Its next step is `../../ui/docs/design/OWNERSHIP.md`; what runs is in `ui/ARCHITECTURE.md`.

Status: G, S and L built; P and R begun; one layout engine and one
element record (§8 says where each stands). Next: the element tree owned by the
graph, one record in columns (`../../ui/docs/design/OWNERSHIP.md`).
Proposed 2026-12-09. It follows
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

## 5. Each stage against the model

A stage "uses families properly" when (i) its values live in a family keyed
by element in the root `Cx`, (ii) each member is a function of its
structural neighbourhood only (its own inputs, its parent's inherited
value, its children's aggregates, its offset in its parent), so a change
reaches the members whose inputs changed and no others, and (iii) its
consumers read the family's changes (`changed_since`, `Draft::changed`),
not a queue kept beside it. Where each stage stands:

| Stage | (i) a family in the graph | (ii) members local | (iii) consumers read its changes |
|---|---|---|---|
| element inputs | no: the element store (`graph::Elements`), mirrored into `Scene::nodes`/`children` by `plan`/`apply` | yes | the mirror reads the store's `touched` list |
| style | no: `rules_cache`, `text_cache` (hash maps), `attribute::edited`, `forget_below` in `graph.rs`; `Scene::resolved` exists but craft_ui's grammar does not inherit (`Params::INHERITS = false`) | yes (`step(parent, own)`) | no: style changes are `Command`s and dirty flags |
| layout | yes: `Scene::bounds`, a projection whose rule runs craft_flat (an inner scheduler, as FAMILIES.md §3.10 allows) | yes since 1f2f655 (parent-relative) | partly: the store copies rectangles back as absolute ones (`publish`, `move_below`) |
| paint | no: `Node::segment`, `extent`, `ink`, `index` in the store, dirtied by `take_moved` and `invalidate_with` | no: segments, extents and ink are in content-space device pixels, so a row moving moves every descendant's value | no |

## 6. The redesign, by stage

Each step is measured (the inbox benchmark, callgrind instruction counts
on its operations, `tests/memory.rs`) and keeps the UI suite green on
scene-flat, with `WebApp::check_frames` (incremental paint equals a full
repaint) on for the paint steps. The public API stays.

**G. Local geometry (paint and the store).** Condition (ii) for paint: an
element's segment, extent and ink in its own device-pixel space (origin at
its whole-pixel corner), its offset from its parent's corner kept apart.
Absolute positions become what they are, a scan: walks (emit, damage,
occlusion, hit testing) add offsets as they descend (`Place::shift` gains
the element's offset), and `layout(el)` outside a walk sums the chain.
The store keeps the scene's local rectangles; `move_below` goes. A
rigidly moved row then changes one value, its offset: insert_top and
remove from ~124 and ~71 ms toward the cost of one row (gate: under 10 ms
at 5k).

**S. Style as a family.** `Scene::resolved` with craft_ui's own grammar:
`Inherited` is `(RulesNode, ResolvedText)`, `step` the equations of
`style/attribute.rs`; `rules_cache`, `text_cache`, `edited` and
`forget_below` go. The store's readers of resolved style (layout
parameters, text measuring, paint) read the projection's members.
Layout parameters become a map over it (`cx.map(resolved, params)`:
pointwise), shared by value as `plan_of` shares them now. Gate: mark_10pct
and theme switches no slower; `styles_computed` counts only elements
whose resolved value changed.

**L. Layout over the element families.** The element inputs live in the
scene's collections, written by the binding families directly (U1's
attributes into columns): the store's `touched` list, `plan` and `apply`
go, and the store reads parent, children and rectangles from the
families. `Scene::bounds` stays a projection running craft_flat; its
inputs are `cx.map(resolved, params)` and the content family. Gate:
mount, filter, unmount no slower; the mirror gone from their profiles.

**P. Paint as a family.** `segment(e)` a map over `resolved(e)`, `e`'s
size (not its position: G) and its text layout (a family too, keyed by
element, from the text cache); `extent` and `ink` a fold over children
(the tree's fold shape) plus offsets; the frame reads the segment family's
`changed_since` for damage instead of `dirty`/`queued`. Members are made
when read, so culling (`cull_distance`, `stale`, `wake_stale`) becomes
demand: rows nobody draws have no segment. Gate: paint work for
insert_top proportional to rows in view.

**R. Regions as Z-set consumers, rows as template instances** (§4.1–4.2):
`for_each_in` over a selection reads its changed keys; then rows of one
template become members of per-site families. Gate: bytes per inbox row
and filter time each down 3×.

Order: G, S, L, P, R. G first: it is the precondition of (ii) for paint
and the largest measured cost after filter. S before L, since L's layout
parameters are a map over S's family. P last of the stages: it reads S's
and L's families and G's local values.

## 7. What does not change

- The engine's single-cell path (one input, one derive): templates and
  shapes apply where there are many instances.
- `cx.input`, `derive`, `keyed`, `filter`, `which`, effects and scopes as
  the app sees them.
- craft_flat's solver: R1 changes what it publishes, not how it solves.

## 8. Where it stands (2026-12-09)

Instruction counts are callgrind's, on the inbox app (`bench_compare`,
scene-flat, release), at the row count given.

**G, S, L: built.** The store's edits write through to the scene's
families (`graph/scene.rs`: `linked`, `unlinked`, `restyled`, `content`
from `Elements`); `touched`, `plan`, `apply` and the mirror are gone, and
style resolves in `Scene::resolved` with craft_ui's grammar. Resolve runs a
depth level at a time on craft_planes' pool (`Pool::map`), the same on 1
and on 4 threads (`incremental_equals_from_scratch_on_threads`, the UI
suite under `CRAFT_THREADS=4 CRAFT_PAR_LEAST=1`). At 5,000 rows the
pool brings no wall-clock gain: the pointwise step is ~6% of mount, and a
tree family's settle commits on one thread (`examples/tree_family.rs`).

**P: own frames (2026-12-10).** What paint keeps of an element (its
segment, extent and ink) is in its own frame, from its whole-pixel
corner, with its offset from its parent's corner beside it (`Node::at`).
Walks pass each element the place its parent's children get and read
its state through `entered` (that place moved by `at`). A row carried by
whole device pixels keeps every value but `at` (`Graph::slide`), whatever
lies below it. The store keeps rectangles from the parent's corner and
sums a window rectangle when it is read, once an epoch, without
allocating (`Elements::window_rect`); `publish` no longer rewrites a
moved subtree. A clip whose scroll range alone changed is not recomputed
(its segment, extent and ink stand; its region is damaged). A row slides
only when the carry is its one change since the last frame
(`carried_alone`); otherwise it goes through the queue. insert_top at
5,000 rows (2 reps, edges snapped): `paint_frame` 29.8M (before stage A)
→ 14.2M → 11.6M; the store's `publish` 25.2M → 3.0M; the whole op 102M →
76.5M. At 1,000 rows paint is 6.1M.

**P: runs (2026-12-10).** The gate is met for paint: insert_top's
`paint_frame` is 4.85M at 1,000 rows and 4.94M at 5,000 (2 reps, edges
snapped; it was 6.1M and 11.6M). Three changes did it:

- Frames' corners and what is left of them are computed in `f64` from
  layout units (`corner_of`, `framed_bounds`), so a rectangle moved by
  whole device pixels keeps its remainders bit for bit wherever the scale
  multiplies exactly (1, 1.25, 1.5, 2, 2.25). A row moved so needs only
  its size checked, not its segment's key.
- The store reports siblings moved alike as one run (`Elements::runs`):
  at least 16 consecutive siblings, each moved by the same whole device
  pixels, its size kept, and nothing else changed since paint last took
  the moves. Run rows go into neither `moved` nor `carried`.
- A parent's child index is kept in runs of about 64 children
  (`frame::Run`), each with a shift that its children's offsets add
  (`Node::at` = own + run's). It follows children as they come, go and
  change extent (`index_insert`, `index_remove`, `index_note`) and is
  rebuilt only when their order changes. `Graph::shift_run` adds a store
  run's move to each whole index run it covers and moves the few rows of
  a partial run one by one. It reads only the rows the canvas shows,
  before and after, to damage them and mark them painted. The parent's
  extent and ink grow by the runs' bounds. A row not plain (clip, effect,
  rotation, z-order, non-local segment) goes the old way.

**P: the whole op (2026-12-10).** insert_top no longer grows with the
list anywhere. At 2 reps it is 15.2M at 1,000 rows and 19.1M at 5,000
(it was 24.1M and 70.6M). The difference is vectors growing by doubling
(`RawVec` growth and the zeroing of a resize), which happens a few times
over a list's life, not per op: without it the op is 10.4M and 10.9M.
Each layer that walked the later siblings now moves them by runs of about
√n (at least 64) with a shared shift (`craft_planes::runs::SlotRuns`):

- The scene's craft_flat walk stops at the first later sibling that only
  moves (`WalkStep::Rest`): known, not open, its parent's size across the
  axis standing, no open child to its left, a move of whole device
  pixels along the stack's axis, a stack whose children shift together
  (`Tree::shifts_together`). It adds the move to the runs after it and
  re-publishes the few members of its own run. The scene's bounds hold
  each rectangle less its run's shift (`SceneStats::shift_of`), and the
  layout rule reports each shift once (`SceneStats::take_shifted`). A
  grammar asks for this (`Grammar::shifts`); craft_ui does.
- The store keeps the same runs over its own child lists (`Elements::
  shifts`): a rectangle is its entry plus its run's shift. A scene shift
  moves the runs and goes to paint as one run to the last child
  (`take_runs`, count `None`), which `shift_run` takes as it takes the
  store's own runs.
- A scroller's reach (`scroll_max`) reads, for a parent kept in runs,
  each run's farthest corner and the members whose children overflow
  them, kept per run until its stamp moves (`Elements::runs_reach`).
  Debug builds check it against the row-by-row reach.
- craft_flat rechecks whether a slot keeps its lengths only where a
  declaration changed (a relinked parent's children read only their own
  declaration and their parent's), and keeps the lengths in blocks of
  4,096 slots (`Kept`), so a slot that starts or stops keeping one moves
  its block's lengths, not every length.
- The scene's `apply` places an added or moved element before its next
  sibling, the last of a list's first, so the list is in order without
  comparing it whole. A move within a list counts in the element's
  `Node::moves`. Debug builds compare the lists whole. The list scans
  (`index_in`, and `Live::link`) search from both ends at once.
- A delta region keeps its rows' places in runs too (`RowPlaces`). A
  row's index is a cell computed when read, from its run's version
  (`RowIndex`): placing a row bumps the versions of the runs after it,
  and an index nobody reads costs nothing. The rows that finished leaving
  are listed as they land, not found by a scan.

What stays linear in list length is memory traffic of constant size per
row: inserting into a `Vec` of children (the scene's lists) moves the
rest by `memmove`, a few hundred instructions at 5,000 rows. A row
inserted in the middle of a long list is also found by a scan from the
nearer end.

**R: one step.** `for_each_in` over a selection or a group reads the keys
that changed (`Order`: `changed_since` on the selection's ranks), mounts a
new key's row before the row of the key after it, drops a gone key's row
and moves only a key whose place changed (`regions::delta_region`;
checked against the whole-list region in `tests/delta_region.rs`). The
scene removes the rows a filter drops together, one rewrite of the
parent's child list (`Scene::remove_all`), not one per row. At 1,000
rows: insert_top 23.5M → 19.9M, remove 14.2M → 12.0M, edit_text 12.4M →
9.8M; filter_x2 174M → 169M.

The R gate (filter time and bytes per row down 3×) is not met, and the
profile says why: of filter_x2's 169M at 1,000 rows, the scene's layout
projection takes 48M (the solve 9M of it), resolve 26M, removing elements
from the scene 24M and from the store 15M, mounting 30M and the store's
commands 28M; the rows' own reactive structure (scopes, rules) is a small
part. An element is kept three times (the store's `Node`, the scene's
`nodes`/`styles`/`children` entries, craft_flat's tree), at ~2.1 KB for
an empty element. Template rows (per-site families) cut the rows' rules;
the 3× needs one element record, read by the scene's families in place of
the store's copy.

**One engine, one record (2026-12-09, later).** The scene on craft_flat
is craft_ui's only layout: the store's craft_layout solve, craft_flat on
the store and the `CRAFT_LAYOUT` switch are gone, and the store keeps no
solver records (a pass that found the scene busy would leave the layout
due; none does in the suite). The element's derived record is held once:
resolved styles are interned (`scene::Resolved`, one per distinct value,
so a list's rows share their sites' values), the store keeps the scene's
shared `LayoutParams` instead of its own table, the scene keeps an
element's own style inline, and bound text marks its origin in the
`Node`. Template rows share what a site holds the same in every row
(`rx/template.rs`): its base style, its condition styles and the style
its rule computes. Bytes per element (`tests/memory.rs`):

| | before | after |
|---|---|---|
| empty div | 905 | 757 |
| inbox row | 50,770 | 39,450 |
| settings row | 43,120 | 28,700 |

The inbox row is now near the store engine's 37.9 KB; the 3× gate (~26.5
KB, a third of the 79.4 KB measured before params were shared) is not
met. What a row still holds is mostly its own: its
texts (shaped runs, lines, text parts: ~7 KB), its rules and their
closures, and one entry per element in each of the store's `Node`s, the
scene's collections and projections and craft_flat's tree. The next cut
is per-site families proper: a site's rule as one closure called with
the row's key, not a closure per row.

**Rules, not closures per row (2026-12-10).** A binding family member may
run a compute its family shares (`Cx::share`, `bind_shared`): a site's
rule, once, whose members differ only in their targets. An element's
style is a family's member too (`bind::Families::style`), not an effect
of its own. `for_each_in(shown).template(|Template { item, .. }| ..)`
builds the row's view once: each element is a site, each of its rules
(text, style with its conditions' output, tab stop, value, label, flags,
states) a shared compute reading `cx[item]` as the row it runs for (the
row is in the member's target; the family enters it around the compute).
Its handlers are bound once; each row's element holds the site's table
and its row, which a dispatch enters while it delivers.
A row is its key: its elements and their members. A template with what a
row holds of its own (an id, a transition, a component, a region, a cell
it writes) is built per row, as `row` does. Bytes per row
of an inbox list over a keyed collection (`tests/memory.rs`,
`list_costs`): `row` 41,620, `template` 39,510. The closures were a
small part: what a row holds is now its elements' records (the store's
`Node`s, ~8.6 KB at peak; craft_flat's tree and member columns, ~7.5 KB;
the scene's collections and projections, ~4.5 KB), its texts (~6.5 KB)
and the engine's slot records and members (~5.5 KB). Those are the next
cuts: shared text blocks, per-site element columns, repeated subtrees.

Shared text blocks (`TextSystem::shared`): an element's laid-out text is
shared with the element that lately showed the same words in the same
format (a row's labels and buttons), most recent first; text with styled
runs is its own. Inbox list row: `row` 40,430, `template` 38,330;
37,930 with a row's members held without room to grow. Handlers are
shared per site too (above).

What a template row holds, measured live after the mount
(`MEMORY_PEAK=1 MEMORY_LIST_N=2000`, dhat; vectors at their grown
capacity, ~24% over the elements' count): the scene's collections,
projections, links and flat solve, ~9.7 KB; the store's records (`Node`
192 B, its link slot and rectangle), ~8.6 KB; craft_planes's slot records,
binding members and their last values, ~8.5 KB; craft_flat's tree and kept
facts, ~4.1 KB; texts, ~3.7 KB. Rules are no longer the cost: a row's
elements are, held three times over (the store, the scene, craft_flat),
each with its own links. The next cut is one element record whose links
the scene and craft_flat read (`F4`), not more sharing of what a site
computes.

**One link identity (F4, 2026-12-10).** An element's scene record is
named by its store slot (`craft_scene::El` is the slot index,
`Scene::insert_as`), and craft_flat's node by the scene's element (a
numbered tree, `Tree::numbered`): the three records keep their columns
but no longer map one name to another (`Links`, the scene's flat
`nodes`/`els` maps are gone). A freed store slot is reused only after the
layout pass that saw it go (`Elements::retired`), so a scene or flat
change never names a slot's next element. An element's own style rules
(`Own`) are shared by value with the elements lately styled the same way,
so a template's rows hold one per site. Inbox list row: `row` 38,280,
`template` 35,780 (from 41,620 and 39,510 before F2). The store's `Node`
stays: its census (`__element_census`) finds its fields set on nearly
every element of a list (the segment's locality on all, its body and
footprint on 62%), so moving any out of line saves bytes on few elements
while adding an indirection on all.

**F5, measured and not built (2026-12-10).** Paint segments shared by
value (a body's rectangles relative to its origin, one body for the
elements painted alike) were built and measured: an inbox template row
35,780 → 35,766 bytes, and bench_compare's instructions at 1,000 rows
5.126G → 5.132G. A list's rows outside the view build no segment (they
are culled), so only the rows on screen hold bodies to share, and the
lookup costs what the cheaper moves save; reverted. craft_flat's
per-node records are columns already (links, kind, payload, ids and
facts, ~37 bytes a node, declarations interned in tables), so sharing a
template's repeated subtree would save at most 1–2 KB of a row's 35.8 KB,
for a structural share in every edit; not built. What a row holds is
the scene's, the store's and the engine's per-element records, each
needed per row.

**Windowed lists, first class (V, 2026-12-10).** A windowed list keeps
every row it shows as a key and a height in one tree
(`craft_planes::Measured`: a treap over the rows' order, each node its
subtree's count and height), so a row's top is a prefix sum read in
O(log n), and so are which rows meet the viewport (`meeting`, the same
rows `virtual_window::window` gives over the same tops), a key's place,
and inserting, removing, moving or resizing a row. The list is a region
of the graph (`rx::virtual_list`), not a component over cells:

- *Keys in.* Over a selection or a group (`for_each_in(shown)
  .virtualized(est).row(cx, ..)` or `.template(cx, ..)`) it reads the keys
  that changed (`Order::changed`) and puts each before the key after it,
  as a delta region does; over plain keys (`for_each(..).virtualized`) it
  keeps what the new list shares with the old at its start and end and
  replaces only the rows between. Rows whose keys left go with the change,
  before their rules can read an entry that went.
- *Window out.* Mounting is the difference between the window before and
  now; each mounted row's index is its place in the tree.
- *Heights from layout.* Before each flush round, the layout (brought up
  to date then) measures the mounted rows and hands a list the heights
  that changed in one batch (`layout::measurer`): no bounds cell and no
  effects per row. The flush's rounds settle a window (mount, measure,
  mount the rows the measured heights bring in) within a frame.
- *The reader's place.* A change of keys or heights holds the row at the
  viewport's top (or its bottom, `anchor_end`) and moves the offset by as
  much as its top moved, in the same update (`anchored_offset`'s rule).
- *Focus.* A row holding focus stays mounted out of flow at its top when
  it leaves the window; `ListHandle::focus` scrolls to a key and focuses
  its row once mounted.

Costs (`tests/virtual_rows.rs`, `costs_by_length`, a selection sorted by
rank, template rows; ms per change): 10,000 entries, scroll 0.42, insert
above the reader 0.14, move 0.06, remove 0.13; 100,000 entries, scroll
0.56, insert 0.18, move 0.09, remove 0.14; 96 elements either way.
Mounting reads each key once (8 ms and 74 ms, the collection's own
inserts included).

## Layout reads, not delayed (U2, 2026-12-10)

A rule that reads layout (bounds, scroll range, caret places, a
container query) reads the layout of now: layout is pulled on demand.

- *One seam.* `Cx::on_round` (craft_planes) runs a hook before each flush
  round. craft_ui's (`rx/layout.rs`: `round`) lays out if anything reads
  layout and the tree is stale, delivers state changes, scroll positions
  and measured heights, and bumps one input, `tree`, when the layout's
  epoch moved (geometry, scroll, conditions, preferences, a pass).
- *Outputs are derived rules.* A geometry output depends on `tree` and
  calls `ensure_layout` before it reads; one that only a local condition
  decides (hover, focus) depends on its element's state stamp and does
  not lay out. The outputs phase, its pending list and its once-a-frame
  writes are gone.
- *Feedback settles in rounds.* A size that follows its own bounds
  reaches its fixed point in the frame it starts
  (`tests/feedback.rs`, `engine_claims.rs`:
  `a_layout_read_sees_the_layout_now`); one that never settles stops at
  the round limit, and the next frame goes on from there
  (`a_bounds_feedback_loop_does_not_hang`,
  `a_container_query_that_feeds_back_does_not_hang_a_frame`).
- *Nothing reads, nothing pulled.* With no reader, the frame lays out once
  after the flush, as before: an app that reads no layout pays nothing
  for the hook. Host reads outside rules see the last layout.
