# The element tree owned by the graph: one record, columns, stages

> **Status.** Active design, not built yet: the roadmap's A4 and A7 (`ui/ROADMAP.md` §1).

Status: design, proposed 2026-12-11. It is the "change of ownership" that
`reactive/FAMILIES.md` §3.10 and U4 wait on, and the next step after
`../../../docs/history/FAMILIES_UI.md` §8 (G, S, L, P built; F4 gave the store, the scene and
craft_flat one element number). Numbers are from today's code (999217a):
`tests/memory.rs` under dhat at its peak (2,000 template inbox rows, 25
elements a row), and callgrind on `bench_compare` (the inbox app, release,
edges snapped, 1,000 rows), unless they say otherwise.

## 1. The change

Today an element is kept by three owners, each with its own links, its own
copy of the layout facts it needs and its own change tracking, kept in
step by writing through and publishing back:

1. **the store** (`graph::Elements` in craft_ui's thread-local `Graph`):
   links, the shared layout parameters, rectangles, the paint record
   (`Node`), moved lists and runs;
2. **the scene** (`craft_scene::Scene`, five keyed families in the `Cx`):
   `nodes` (parent, content), `styles`, `children` (a `Vec` per parent),
   `resolved` and `bounds` (projections with change logs), and the layout
   rule's glue (`scene/flat.rs`: specs, keys, corners, sizes, scratch);
3. **craft_flat's tree** (`Tree`, inside the layout rule): links again,
   kinds, declarations, items, kept lengths, facts.

The change: **one element space, owned by the graph, whose attributes are
columns indexed by the element's slot, and whose stages (style, layout
declaration, layout, paint) are families with an inner scheduler that read
and write those columns.** Nothing is mirrored. A structural edge (fold,
broadcast down, scan) is read off the one link column, as FAMILIES.md §3.2
says it should be. The store, the scene's collections and craft_flat's
links go; what stays of each is the part only it computes.

## 2. Where an element is kept today

### 2.1 Bytes

A template inbox row, by holder, at the heap's peak after mounting (dhat,
bytes as allocated, vectors at their grown capacity):

| Holder | Bytes a row | A element | What |
|---|---:|---:|---|
| store (`Graph`, `Elements`) | 14,388 | 576 | `Option<Node>` 224 B each (7,340 a row with growth), the command queue's capacity (2,622), text parts (1,408), slots, rectangles, runs |
| scene (`Scene`, layout glue) | 11,032 | 441 | layout glue's columns (2,175), resolve's output (2,097), the bounds log (1,311), keyed indexes (`Sorted<El>`, 1,082), child lists (1,049 + 666), flat keys (800), styles, resolved log, nodes |
| craft_flat (`Tree`) | 5,891 | 236 | frames (2,228: the frame table grows ~16 entries a row, see §8), solve scratch (997), links and kinds (655), folds, kept lengths |
| binding members | 4,764 | 191 | last values of bound text (3,408), the row's template instance |
| text | 3,622 | 145 | shaped runs, paragraphs, shared blocks |
| engine | 1,488 | 60 | change logs (`LogCol`, 590), reconcile, marks |
| style | 986 | 39 | the style rule's member values |
| **all** | **42,312** | **1,692** | (38,862 live after the peak, `list_costs`) |

The element's *structural* record (store, scene and craft_flat together)
is 1,254 bytes of the 1,692. Of it:

- **links three times**: the store's `Slot` (parent, first, last, next,
  prev), the scene's `nodes.parent` plus a `Vec<El>` of children per
  parent, craft_flat's `parent`, `last`, `next`;
- **rectangles four times**: craft_flat's kept lengths, the glue's
  `corners` and `sizes` (plus `now`, `was`, `shown` scratch by slot), the
  scene's `bounds` projection, the store's `rects` (and its window-rect
  cache), each `Lu`/`Len` an `i64`, a rectangle 32 bytes;
- **declarations three times**: the store's `Arc<LayoutParams>` (1,128 B,
  shared), the glue's spec and measure keys, craft_flat's kind, payload,
  frame id, item id;
- **change tracking three times**: the store's `moved`, `changes`,
  `carried`, `runs`; each keyed family's readers and sources words and its
  change log (`LogCol`: 16 B a change, 8 B a slot); craft_flat's `dirty`,
  `reframed`, `added`, `relinked`;
- **a key index per family**: each of the scene's five families finds an
  element by binary search in a `Sorted<El>`, although `El` is a dense slot
  since F4.

### 2.2 Instructions

`filter` toggles a filter twice: 667 rows (about 16,700 elements) unmount,
then mount again. At 1,000 rows it is **1.51G instructions** (122 ms; it was
115 ms at 9fef889, so this is not a regression of this week's work):

| Where | Ir | Share | Kind of work |
|---|---:|---:|---|
| craft_flat `solve_edits` | 401M | 27% | of it: `memmove` 149M (kept lengths' blocks shifting as slots start keeping one), the layout proper (`propagate_in`) 102M, sorting dirty lists 27M, size memo 24M |
| scene layout glue `Flat::apply` | 207M | 14% | mirroring the scene into craft_flat: adding nodes (61M), declaring (45M), sorting the change lists (57M), keyed lookups |
| store `create_styled` | 234M | 16% | `Elements::add` (75M, of it 59M writing through to the scene), `set_style` (159M, of it 65M interning styles, 40M writing through) |
| keyed lookups everywhere | 155M | 10% | `Sorted<El>::get` 108M, `Cx::get` on `Keyed<El, Node>` 30M, `get_or_insert` 17M |
| depth of an element | 62M | 4% | `Depths::of`: a `BTreeMap` built per run, walking parents |
| the rest of mounting | ~200M | 13% | scopes, rules, bindings, `format!` in the app |
| change logs, publishing | ~50M | 3% | `out_write_changed`, `note_whole`, `changed_since` |

About 90,000 instructions per element mounted or unmounted, of which
laying it out is ~6,000 (`propagate_in`). Most of the rest is one owner
telling another what changed, and finding an element by key.

## 3. The model: an element space and its columns

### 3.1 The space

An **element space** `E` is a dense key space: slots `0..n`, each with a
generation (an `El` is slot and generation, as the store's is today and
`verus/slots.rs` models). Slots are freed and reused as one; there is no
second numbering to keep in step, so the store's `retired` list (a slot
held until the scene has laid its removal out) goes.

### 3.2 Columns

Each attribute is a column: a `Vec` by slot in chunks that double
(FAMILIES.md §3.1: a value never moves, the waste at most what is used),
with a changed bit per slot. Input columns are written by mounting and
bindings; derived columns by a stage.

| Column | Type | Bytes | Written by | Read by | Replaces |
|---|---|---:|---|---|---|
| `links` | parent, first, last, next, prev: `u32` × 5 | 20 | mount, unmount, moves | every stage, walks | store `Slot` links, scene `nodes.parent` and `children`, craft_flat `parent`/`last`/`next` |
| `depth` | `u16` | 2 | with `links` | resolve's levels, layout's order | `Depths` (62M in filter) |
| `kind`, flags | `u8` × 2 | 2 | mount | layout, paint, a11y | store `Node::kind`, craft_flat `kind` |
| `own` | `Arc<Own>`, interned | 8 | bindings (style) | resolve | scene `styles` |
| `content` | text part id | 4 | bindings (text) | decl, measure, paint | scene `nodes.content`, store text part pointer |
| `state` | `u32` | 4 | events | resolve (conditions), rules | store `Node::state` |
| `resolved` | `Resolved`, interned | 8 | resolve stage | decl, paint, text | scene `resolved` projection and its log |
| `decl` | `u32`: one interned craft_flat declaration (kind, payload, frame, item) | 4 | decl stage (a map over `resolved`) | layout | store `params`, glue specs and keys, craft_flat `payload`/`frame_ids`/`items` |
| `lengths` | kept lengths, `i64` × 2, dense | 16 | layout stage | layout | `Kept` blocks (and the 149M `memmove`) |
| `rect` | local corner and size, `i64` × 4, plus run | 36 | layout stage | paint, hit testing, rules | glue `corners`/`sizes`, scene `bounds`, store `rects` |
| paint | segment, extent, ink, offset, run, index | ~150 | paint stage | the frame | the rest of store `Node` |

What is not here stays where it is: text layout (`TextSystem`, shared
blocks), `Extra` (few elements set it), handlers, the app's scopes and
rules, craft_flat's declaration tables and its solve's scratch.

### 3.3 Stages are families with an inner scheduler

A stage is a derived family over `E`: its sources are columns, its output
a column, its task a batch over the slots marked dirty, which writes its
output and marks what changed. The engine knows its edges by shape, and
none is stored per element:

| Stage | Output | Reads | Edge shapes |
|---|---|---|---|
| resolve | `resolved` | `own`, `state`, parent's `resolved` | pointwise; broadcast down (a changed value dirties its children) |
| decl | `decl` | `resolved`, `content`, parent's `decl` (free layout) | pointwise |
| layout | `lengths`, `rect` | `decl`, `links`, text measures | fold (up), broadcast (down), scan (siblings, in runs of about √n) |
| paint | paint record | `rect`, `resolved`, `content` | pointwise; fold (extent, ink) |

craft_flat stays the layout stage's scheduler (FAMILIES.md §3.10: "a
specialized scheduler for the layout stratum"), but over the space. It is
already generic over `engine::Graph` (parent, fold, broadcast by slot);
`Tree` implements it with its own links, and the space implements it with
the one `links` column and the `decl` column. craft_flat keeps what only it
has: declaration tables, text records, facts and pure min-contents, and
its solve's scratch.

### 3.4 Changes

A stage's run gives the slots whose output changed (`Draft::changed`,
today's projection delta), in one list. Each consumer gets that list,
not a log replayed per family. Writes to input columns set a changed bit
and push the slot once; the next stage reads the dirty words. The change
logs (`LogCol`), the store's `moved`/`changes` and craft_flat's own dirty
lists become one changed list per column per round.

### 3.5 Rules that read the tree

A rule that reads a member (`bounds(el)`, a caret place, a scroll range,
an element's state) depends on that member: an edge from the reader to
`(rect, el)`, made as any read is, so it runs again only when that
rectangle changes. Today every geometry read depends on one input, `tree`,
bumped whenever layout's epoch moves, and only the equality cutoff stops
the cascade (the departure from minimal runs noted in the fidelity
review). Members get reader words only in the columns rules read (`rect`,
`state`, scroll, caret), in chunks, so a column nobody reads costs
nothing for them.

## 4. Ownership and borrowing

As built (2026-12-13). The plan below this section's first draft put the
space and its columns *in* the `Cx` as one family record. What was built
keeps the columns out and puts only the edges in (§7, "§4 as built: the
split", with its measurements). The original plan is kept at the end of
this section for the record.

**Who owns what.**

| Owner | Holds | Borrowed as |
|---|---|---|
| `Elements` (craft_ui, one per window) | the `Space` (links, generations, free slots; `Arc`, shared with craft_scene and craft_flat), each element's `Node` and its boxed `Extra` (handlers, scroll, tokens read, kept style, flash scope, reading order, live-region text, …), the rectangle record | plain fields: `&` to read, `&mut` between rule runs; the borrow checker checks them |
| `Rects` (craft_scene, `Rc` shared by `Elements` and the scene's layout) | per slot: the published base, the engine's own corner and size (`Placed`), and the runs of long lists' rows with their shifts | `&self` throughout: cell columns (`craft_space::Column`) and one `RefCell` for the runs; a rebase moves base and corner together |
| `Live` (the scene beside the store, owned by `Elements`) | craft_scene's columns over the same space (style, kind, scroll, anchor interned as `Own`; resolved style; measured texts) and craft_flat's tree | lent to each pass |
| `WindowState` (craft_ui) | window state only: pointer, focus, overlays, compositor, damage, a11y ids, theme, text system, and registries of the few elements that set a rare feature (`themed`, `flash_scopes`, `sticky`, `concentric`, …: lists of `El`, pruned lazily) | `Graph<'a>`, a view made per access (`graph::with`, `peek`), lends state and columns together; `Deref` to the state, so columns and state borrow apart |
| The `Cx` (craft_planes) | rules, their values and edges, and one *member* per slot some rule read (bounds, scroll range, state word, children list, caret place): no element data, only readers | through `Cx::get`; a member is made by its first read |

**Reads.** A rule reads element data through the graph's API (bounds,
ranges, states), which reads the members of the slots the value depends
on and then the columns directly.

**Changes.** While any rule reads geometry, the stages list what they
changed (`elements::Touched`: rectangles written, styles resolved,
links, moves, scrolls, run shifts). The root's round hook hands the lists
to `Cx::touch`, which wakes those members' readers alone; past 16,384
slots, a resize or a rebuilt scene, every reader runs again.

**Writes.** Mounting creates the element in `Elements` and the scene's
columns in one step; a binding's delivery sets its target's field
directly (U1). craft_scene is still a store of its own over the shared
space: its `Own` record interns the style, kind, scroll and anchor so a
pass compares one id per element. It goes when the scene reads
`Elements`' record and is told of changes instead (A4's remainder).

**Threads.** The columns are plain data, so a stage may split them: style
resolution and the layout solve do (`PERFORMANCE.md`, "Threads"). Rules
run on the solving thread.

**What it gives up.** A new kind of element read takes a column of
members and a place in `Touched`. Handles are checked by the space's
generations, not by a brand.

**The original plan (not built).** The space in the `Cx`, as one family
record of a new kind whose column storage the record owns, as a
`KeyedCol` owns its values. Its owner would get `&mut` access between rule
runs (`cx.space_mut(space)`), checked in debug builds by a borrow flag;
rules would read members through `&Cx` and get edges; stages would run as
the space's producer when a read finds it stale. `Graph` would keep window
state alone; craft_scene would become the stages' library over a space,
its keyed collections, `insert_as`, `apply` and `Live` gone. It was
dropped because putting the columns in the `Cx` meant `UnsafeCell` borrows
the compiler cannot check, and a stage could not split a column across
threads; the split above keeps both.

## 5. What it buys

Projections, each to be measured at its step (§7).

**Memory.** The structural record from 1,254 bytes an element to about
300 (the columns of §3.2, about 254 bytes, with a fifth for chunk slack),
the paint record included. An inbox template row from 42 KB at peak (38.9 KB
live) to about **17–21 KB**: the 3× gate of R (~13 KB) is then a matter of
text and binding members, not structure.

**Instructions.** In filter's 1.51G, the work that exists only to keep
owners in step or to find a key: the kept lengths' `memmove` (149M),
keyed lookups (155M), `Depths` (62M), the mirror in `Flat::apply` (about
165M of its 207M; declaring stays, as the decl stage), the store's
write-through (about 100M), logs (about 25M). About **650M, 43%**; filter
from ~122 ms toward ~70 ms at 1,000 rows, mount and unmount alike. The
layout proper is unchanged; reading dense columns in place of
`Kept::at` (two popcounts a read) and keyed lookups makes it cheaper, not
yet measured.

**And more.**

- *Minimal runs for geometry readers* (§3.5): the coarse `tree` input
  goes.
- *The audit covers layout*: recomputing a stage from scratch and
  comparing its column is one statement with rule 1 for rules (FRAMEWORK
  §15.1), which the audit cannot check today, the layout being outside the
  graph.
- *Parallel stages*: resolve and layout's broadcast run a depth level at a
  time over dense columns (`split_at_mut` by slot ranges), with no keyed
  family to contend on; resolve already runs levels on the pool through
  the keyed families.
- *No retirement, one generation*: a freed element is gone from every
  column at once.
- *Paint for a GPU*: `rect` and the segments are already per-slot arrays,
  the shape of instance buffers.
- *Less code*: the store (`elements.rs`, 829 lines), the write-through
  (`graph/scene.rs`, 564), most of the glue (`scene/flat.rs`, 794) and the
  scene's collections go; the stages stay.

## 6. Risks and open questions

- **Borrowing.** Bindings deliver inside a flush, with the `Cx` borrowed;
  they must write columns without the keyed machinery's per-write cost
  and without aliasing a stage that is running. The space's owner access
  is allowed only outside rule runs, as `KeyedCol`'s writes are; the
  layout stage runs inside the producer's run, where it is the only
  writer. To prove out first (O1), with a debug borrow flag.
- **Brands and modes.** The space is `Local` (the UI writes on one
  thread); parallel stages read it through slices, not through `Shared`.
- **craft_flat's tree is also its own user's.** craft_flat's tests and
  parity runs keep `Tree`; the space is a second implementation of
  `engine::Graph`. Two implementations to keep equal: the parity tests run
  both.
- **A large change.** Each step below keeps the UI suite and
  `check_frames` green, and the scene's keyed families can be backed by
  columns one at a time, since `El` is the slot already (F4).
- **Chunked columns.** A chunk lookup is a leading-zeros count and a shift;
  if that shows on the hot paths, one `Vec` per column grown by doubling
  is the fallback (values move then; nothing holds a reference across a
  growth outside a stage).

## 7. Steps, each measured before the next

| # | Step | Gate |
|---|---|---|
| O0 | Quick wins without the ownership change: kept lengths dense by slot (`Kept` → two `Vec<Len>` and the presence words); an element's depth kept with its links instead of `Depths`; why the frame table grows per row (§8) | filter −10% or more (149M + 62M at stake); memory per row not up more than 0.4 KB |
| O1 | craft_planes: the space (dense slots, generations), columns with changed bits and per-round changed lists, owner access between runs, per-member read edges for chosen columns | a member read ≤ 3 instructions; craft_planes' profile workloads within 1%; `verus/slots.rs`'s model reused for handles |
| O2 | One structure: the `links` and `depth` columns. The store's `Slot` links, the scene's `nodes.parent` and `children`, craft_flat's links all read from it (`engine::Graph` over the space) | `Flat::apply`'s adds and sorts out of the profile; no `Vec<El>` of children; filter −25% cumulative |
| O3 | The scene's families as columns: `own`, `state`, `resolved`; the resolve stage over depth levels | `Sorted<El>` out of the profiles; resolve's output log gone |
| O4 | The `decl` column: one interned craft_flat declaration per distinct parameters; craft_flat's per-node kind, payload, frame and item ids, the store's `params`, the glue's specs and keys go | mark_10pct and theme switches no slower |
| O5 | One rectangle: the `rect` column (local, with runs); the glue's corners and sizes, the scene's `bounds`, the store's `rects` go; geometry readers depend on `rect` members, the `tree` input goes; the audit recomputes layout | insert_top no slower (15.2M / 19.1M); resize faster; the audit green on the UI suite |
| O6 | The paint record as the space's paint columns; `Elements` and `Live` gone; `Graph` holds window state | an inbox template row ≤ 21 KB; filter −40% cumulative |
| O7 | Proofs: the links' invariants (a list per parent, depth = parent's + 1) and `SlotRuns`' law (base + shift = position under insert, remove and `shift_from`) in Verus | in `check.sh` |

**O0, done (2026-12-11).** Kept lengths dense by slot (presence words and
one `Vec<Len>`), depths cached by element and kept between runs (a dense
`Vec`, the last run's entries forgotten at the next's start). Filter at
1,000 rows 1.51G → 1.28G instructions (−15%): craft_flat's `solve_edits`
401M → 240M, the mirror (`Flat::apply`) 207M → 185M, resolve's depths
41M → 21M.

**O1, done as its own crate (2026-12-11).** The space is `craft_space`
(`space/`), not a part of craft_planes: dense slots with generations and a
free list, the links (parent, first, last, next, prev) and depth, in chunks
that double and never move, read and written through `&Space` (cells: no
borrow flags, no `unsafe`), so the store, the scene's rules and craft_flat
share one `Rc<Space>` without a `RefCell`. A relink log (`changed_since`)
stands in for the per-round changed lists. A link read costs 2.1 ns against
0.9 ns for a plain `Vec` (`examples/reads.rs`, 1M slots, random order): the
gate's three instructions are not met literally (a chunk lookup is a
leading-zero count, a shift and two loads); the profiles of O2 are the
real gate. Tested against a plain model (40 seeds × 400 random edits).

**O2, done (2026-12-11).** One link structure: the store (`Elements`)
writes a `craft_space::Space` and keeps no links or generations of its
own beyond a copy of each slot's generation; the scene is built over the
same space (`Scene::shared`) and keeps no child lists and no parents in
its nodes; its rules read the space's relink log (`Scene::links` stamps
each edit for them). craft_ui's write-through passes the next sibling, no
index searched for. craft_flat's mirror (`Flat::apply`) places each run
of relinked siblings before the next sibling that stays: no list read
whole, no index, and its depths are the space's (`Depths` is gone);
nodes `add` declared in a run are not declared again (`set` had doubled
them), and its lists are deduplicated by stamps and ordered by depth by
counting, not sorted. Not done as written: craft_flat's `Tree` keeps its
own links (a ring), maintained by the mirror's edits; reading the space
from inside craft_flat would take its removals and summaries off its own
links, for little left in the profile (`Tree::remove` 7M). Filter at
1,000 rows: 1.28G → 1.24G (O2 alone), `Flat::apply` 185M → 131M.

**O3, the index part, done (2026-12-11).** craft_planes' collections and
projections take a dense index (`Cx::keyed_dense`, `Cx::project_dense`:
a key's slot by its number, a table entry, no search), which the scene's
`nodes`, `styles`, `resolved` and `bounds` use: `Sorted<El>::get` went
from 94M self to 15M (a table read each). With O2, filter 1.51G → 1.112G
(**−26.4% cumulative**, O2's −25% gate met). Not done: the families are
still craft_planes collections (a value by slot behind a key table), not
columns of the space, and resolve keeps its output log.

**O4, scoped, done (2026-12-11).** craft_flat's declarations are found by
the identity of the parameters the store shares (`Grammar::shared_params`,
an `Arc` the resolve stage already hands out per distinct style): a node
whose parameters did not change takes the declaration interned for that
`Arc` (`Specs::of_shared`, a pointer compare over the 64 kept), not one
built and compared from the parameters. mark_10pct at 1,000 rows 80.09M →
78.98M (no slower: the gate), filter 1.112G → 1.104G. Not done: craft_flat
keeps its per-node kind, payload, frame and item ids, the store its
`params`; there is no `decl` column of the space (O6 would hold it). Theme
switches have no bench op; the suite's theme tests pass.

**O7, done (2026-12-11).** Two Verus models in `reactive/planes/verus`,
run by `check.sh`. `links.rs`: the space's links as maps with each parent's
children as a ghost sequence; `make`, `free`, `detach` and `attach` (its
subtree's depths moved, the parent outside the subtree), with the pointer
writes as `craft_space` makes them, keep a list per parent (each child
once in its parent's sequence, `first`/`last`/`next`/`prev` that
sequence's links, a detached slot without siblings) and depth = parent's
+ 1. `runs.rs`: `SlotRuns` over sequences of runs; `shift_from` (a whole
run's shift, or its own run's bases from the member on), `insert` (the
holder's base, value less shift), `remove` (shift folded into the base)
and `split` keep base + shift = value, members distinct. Models, not the
code as written (`sorted.rs` is the code as written). Checked with Verus
built from source (0.2026, Rust 1.100.1): every model verifies but
`shipped.rs`, which that version rejects (a prophetic value in a spec
function's body), unchanged here.

**O5, the readers' part, done (2026-12-11); the gate's resize not met.**
Geometry readers (bounds, scroll ranges, conditions that are not local)
each read a member of their own (`geom`, by output key), not the coarse
`tree` input: when the layout's epochs move, the round hook measures each
reader and moves on only the members whose measure changed, so a reader
whose element did not move does not run. Only caret places still read
`tree`. The audit (`--features audit`, `CRAFT_AUDIT=1`) recomputes every
rule after a settled frame, these readers included: a reader whose member
was not moved would hold a stale value and fail it; the UI suite is green
with it, as with `CRAFT_SCENE_STYLE=check`. insert_top no slower (19.35M →
19.34M at 1,000 rows, 28.43M → 28.16M at 10,000). Resize unchanged
(365.4M → 366.0M at 1,000, 3.668G → 3.677G at 10,000): its cost is paint's
recompute (the culling heap 33M, the context memo 74M, frame origins and
bounds), not the readers or layout, so it waits on the paint record (O6).
Not done: the `rect` column; the glue's corners, the scene's `bounds` and
the store's `rects` stay.

**O6, not done; three pieces (2026-12-11).** Paint's per-frame context
memo is dense by slot, not a hash map (resize at 1,000 rows 366.2M →
361.0M, filter unchanged). Flat's walk keeps what a child reads of its
parent on a stack of the ancestors (the walk is in preorder), not in
three arrays by slot; the space's relink log drops what all its readers
(resolve, layout) have read. An inbox template row 36,987 → 34,741 bytes.
The gates (a row ≤ 21 KB, filter −40% cumulative; filter is at −27%) are
not met, and the step itself (the paint record as the space's columns,
`Elements` and `Live` gone, `Graph` holding window state) is not done.

Where a template row's 34.7 KB is (`tests/memory.rs`, `MEMORY_SITES=1
MEMORY_SMALL=1`, every block attributed, 300 rows): the layout's state
(craft_flat's tree and the glue: 9.2 KB), mounting (the store's `Node`s,
224 bytes each, and `create_styled`: 9.1 KB), the scene glue and its
families (`graph::scene`, the texts' shaping included: 6.1 KB), template
instances (3.9 KB), the text records (1.4 KB). What is left is not slack
but the layers themselves: each element is held by the store, by the
scene's four keyed families, by craft_flat's tree and by the glue, each
with its own rectangle or lengths. The gate needs those to be one record
(§3): the rectangle one column (O5's `rect`), craft_flat reading the
space's links and the `decl` column instead of keeping its own nodes, and
the scene's families columns of the space, not keyed collections.

**The rewrite, stage 1: the rectangle column (2026-12-11).** craft_space
has a `Column<T>` (a value per slot in chunks, and a log of the slots
whose value changed). The scene's layout writes each rectangle there once
(`Scene::rects`); its `bounds` projection keeps a version per element
(what a reader of one rectangle tracks), or, over a shared space (craft_ui,
whose readers keep their own edges), the root's alone; craft_ui's glue
reads the column's log and the rectangles in place. Measured: a template
row 34,741 → 34,804 bytes, filter 1.104G → 1.101G, neither gate moved: a
dense member costs what a column slot does. What it is for is stage 2:
the store's own copy (`Elements::rects`, its mirrored shift runs and its
window-rectangle cache) read from the column and the glue's runs, the
carries paint needs found by the glue's walk (it has each corner before
and after), not by the store comparing old and new.

**The rewrite, stage 2: one rectangle record (2026-12-11).** The column
and the runs are one record, `craft_scene::Rects`: each slot's base in
the column, the runs of a long list's rows with their shifts
(`SlotRuns`, the glue's, no longer mirrored by the store), and, for a
reader that follows changes, each rectangle written with what it was
(`take_befores`). The glue keeps base + shift = rectangle under every
runs edit (a row joining or leaving a run moves its base by the shift),
and a row moved alone within a shifted run is rebased with it, so what
it was reads as the shift left it. The store keeps no rectangles, no
shift runs and no window-rectangle table: it reads `Rects` (a window
rectangle is its own plus its parent's corner, from a fixed table of a
thousand corners read lately), and its carries come from the befores.
A template row 35,802 → 34,275 bytes; the bench at 5,000 rows (measured
mode, one thread) unchanged within noise (mount 747/710 ms against
712/712, resize 98/93 against 94/96, filter 356/355 against 347/364).

**O3, done (2026-12-11): the scene's families are columns.** craft_scene
keeps no `Cx`, no keyed collections and no projections: a scene is its
grammar, the shared space and rectangles (`Rects`), and three columns by
slot (each element's own style, its content, its resolved values), with
the slots whose inputs changed in lists taken once per stage (§3.4), not
logs replayed per reader. Resolve runs over the dirty slots by depth and
hands its owner the slots whose resolved values changed
(`take_resolved_changes`): resolve's output log, the `bounds` projection
and `Sorted<El>` are gone. craft_ui's glue (`Live`) reads and writes the
columns directly. A template row 34,275 → 31,569 bytes. Filter at 1,000
rows 0.983G → 0.871G instructions: **−42% cumulative** from 1.51G (O6's
filter gate, −40%, met). The bench at 5,000 rows (measured mode, one
thread): mount 684/674 → 584/593 ms, filter 343/340 → 299/295, mark_10pct
20.7/19.6 → 18.9/17.4, the rest within noise.

**O6, the record shrunk and `Live` gone (2026-12-12).** What each
element keeps, measured site by site (`tests/memory.rs`, `MEMORY_SITES`):

- The store's node, 224 → 176 bytes: a long list's row fields (its run,
  its place in it, its child index) are boxed on first use, as few
  elements are rows or parents of a long list; a pooled box (`Extra`,
  `TextPart`) is one pointer; a segment's local key keeps a sentinel for
  none.
- A text: `Text` 112 → 40 bytes (inserted values, runs, a message's
  arguments and tooltip boxed together, as few texts have any); a text
  part boxes its inserted values with its spans; a plain text (no fit,
  clamp, ellipsis or single line) is measured by its shared block itself,
  so no measure is made per text; craft_flat's kept answers and the
  glue's text keys use sentinels, not options.
- A craft_space column keeps a change log only when made `logged`; the
  rectangle record's readers take its befores, so it keeps none (it had
  kept sixteen bytes a change, never read).

The scene glue's thread-local (`Live` in a window-local cell, and its
`STALE` flag) is gone: the store owns its scene (`Elements::scene`), edits
reach it there, and a pass borrows it out of the store for the stage runs
(laying out measures texts in the store); an edit made while it is lent
marks it stale, as one that found it busy did.

A template row 31,569 → 26,639 bytes. The bench at 5,000 rows (measured
mode, one thread) no slower: mount 558/577 → 552/553 ms, filter 286/294 →
281/287, resize 87/89 → 86/87, the rest within noise.

**Where O6 stands.** Met: filter −42% (the gate's −40%, with O3). Not met:
the row's 21 KB (26.6 KB). What is left in a row, by owner: the store's
nodes and slots (~6 KB: the paint record, 176 bytes an element), craft_flat's
tree (~6 KB: links, declarations, facts and min-content caches, ~75 bytes
a node, and its text records), shaped text (~3 KB: glyphs, inherent to
distinct texts), template bindings (~3 KB), the glue's per-slot state
(~1.5 KB: corners, sizes and walk marks, 64 bytes a slot), the scene's
columns and the rectangle record (~2 KB). Reaching 21 KB takes the step
as §3 states it, one record: craft_flat reading the space's links and a
declaration column instead of its own nodes, the glue's corners and sizes
folded into the rectangle record, and the store's node split into the
space's paint columns. `Elements` remains the owner of the paint record
and of the scene; `Graph` still holds it.

**craft_flat reading the space's links (A2, 2026-12-12).** A numbered
`Tree` can `share_links` with its user's space: the children's order is
the space's (`first_of`, `after`, `prev_sibling` read it, one atomic field
a step), its own `last` and `next` arrays go, and its `parent` column stays
(where it last counted each node, for its summaries). A child the space
has and craft_flat does not (no node) is passed over. Its user edits the
space first and then tells it (`add`, `move_to`, `remove`); a move among
siblings, which the space has already made, is told by `relinked`. The
glue does that for the elements the scene lists as moved (`Scene::moved`,
filled by `move_before`). The space's own log also lists added nodes and
parents whose children changed, and telling craft_flat those moved
relinked a whole list on an insert (8× the instructions; found and fixed
before commit). `flat/tests/shared.rs` makes the same random edits to a
tree on its own links and one on shared links and compares every
rectangle, child list and nodes-laid-out count.

Measured at 500/1,000 rows: −273 bytes a row (24,822 → 24,549),
template rows −259 (22,837 → 22,578): 8 bytes a node. Instructions at
1,000 rows against the commit before: remove +6.8% (a sibling step
through the space's chunks costs more than the ring's one array read; it
walks the list on a relink), edit +1.6%, mark_10pct +0.5%, select +0.3%,
filter and resize level, insert_top +5.9% (all of it in libc's memcpy
at the same call count).

**Template bindings as families keyed by row (R4 step 1, 2026-12-12).**
A template's rows are a row table in craft_planes (`rows.rs`): a row is a
slot, the same in every site family of the table, and its one edge is
to the entry it is of (`add_row`). A site is one binding family whose
compute, delivery and what it resolves against (its `StyleSite`, its
subtree's theme, the contexts it was built under) are held once; a row's
member is its target at the row's slot (`put_member`), and its value only
where the site keeps one (a text's delivery compares, so a text keeps
none: its run's value goes straight to its delivery). A change to a row's
entry raises the table's slot, which raises the row's slot in each site
(`Kind::Fan`, `fan_out`; as dirty, since a member leaves the row's edge
out of its own sources and so cannot check it). A row ends whole
(`end_row`); the table reuses its slot once buried. Gone: the per-row list
of bindings, each member's rule and contexts, each member's edge to its
entry (an overflow reader list per entry, an overflow source list per
styled member), and the shared computes' bookkeeping.
`tests/bindings.rs` (`row_tables_deliver_what_own_computes_do`) checks a
table's members against bindings with their own computes through random
writes, rows ended and reused, and the table's scope ended.

Measured at 500/1,000 rows: template rows −3,404 bytes a row (22,578 →
19,174), −15%.

**A culled element's segment keeps only its bounds (R4 step 2,
2026-12-12).** A long list's elements are mostly culled (`frame::culled`:
83% in the inbox list), and a culled element's segment is its bounds and
nothing drawn. `Segment` now holds its bounds and a boxed `SegmentHead`
(origin, local key, drawn rectangle, shown opacity, body), made when the
segment is first written; reads see an empty head until then. Its extent,
ink and place stay in the node: a culled element's extent covers its
bounds for hit testing and damage. `Node` 176 → 128 bytes. Template rows
19,174 → 17,997 bytes (−1,177), rows of their own 24,549 → 23,363; a
painted element costs a box more (the windowed list is level).

**O4's `decl` column, assessed (2026-12-12).** In craft_flat a node's
kind, payload, frame and item ids are 13 bytes; one interned id would make
them 4, but a text's payload is its own record (no two texts share one),
so only non-text nodes would share: about 130 bytes a row, against an
indirection on the solve's hottest reads (`kind`, `frame`), where O4's
gate is "no slower". Not done; it belongs with craft_flat reading the
space (above), where the node's own arrays go as a whole.

**§4 as built: the split (2026-12-12).** The columns stay out of the
`Cx`; the edges go in. The store owns the space and its columns (plain
fields, borrowed `&`/`&mut`: the borrow checker checks them, no
`UnsafeCell`, and a stage may split them across threads), and the graph
keeps, per column that rules read, a member per slot some rule read: no
value, only its readers.

- **Reads.** A rule reading an element's window bounds or scroll range
  reads the members of the slots its value depends on: its own and its
  ancestors' (their rectangles, scroll offsets and paint-time transforms
  place it), and for a range its subtree's. A member is made by the read
  (craft_planes' missing-key read, `Cx::get` on a key with no value), so
  a slot nobody reads has none.
- **Changes.** The store lists what its stages changed while any rule
  reads geometry (`elements::Touched`): the slots whose rectangle the
  layout wrote, whose style the resolve stage changed, that were linked or
  moved or scrolled, and the parents of runs a shift moved together (their
  read children woken, since a shift writes no row). The root's round hook
  hands the lists to `Cx::touch`, which wakes the readers of those members
  alone; past 16,384 slots, or a window resize or rebuilt scene, every
  reader runs again (one input).
- **What it replaced.** O5's members per output, which the round hook
  re-measured, every one, whenever layout moved at all: O(readers) per
  frame. That path is gone (no `tree` input, no `geom` members, no
  re-measure loop).
- **Conditions and carets.** A condition that is not local notes what
  each of its terms read while it is measured (`layout::note`): a group
  its chain and the group's state member, a peer the children lists of
  its ancestors (`kids`, listed when a child comes, goes or moves) and the
  peer's state member, a layout fact its chain and subtree, a container
  query its chain, a preference the preferences input. Its rule then
  reads those members. State words are a dense member per slot, touched
  when the word changes. Caret places read their element's chain and
  subtree; a text laid out again lists its slot.

Measured (`tests/geometry_readers.rs`: a list whose every row reads its
bounds; ms per edit, release, against the commit before):

| readers | edit | before | split |
|---:|---|---:|---:|
| 500 | a text outside the list (nothing moves) | 0.37 | 0.056 |
| 2,000 | the same | 1.36 | 0.06 |
| 500 | a middle row grows (the rows below move) | 4.2 | 3.8 |
| 2,000 | the same | 18.5 | 18.2 |
| 2,000 | a row inserted on top (every row moves) | 34.8 | 33.5 |
| 2,000 | the list widened (every row resizes) | 46.0 | 43.2 |

An edit that moves no reader costs the same with any number of readers;
one that moves them all costs what their rules do. With no reader (the
bench app) nothing is listed: filter, select, mark_10pct and resize at
1,000 rows are within 0.7% in instructions (with conditions and carets
moved too: mark_10pct −0.3%, edit +2.9%, the last all in libc's memcpy at
the same call count). The test checks every reader
after each kind of edit, and fails if `touch` is skipped; the UI suite,
its audit build (`CRAFT_AUDIT=1`: every rule recomputed after a settled
frame) and `CRAFT_SCENE_STYLE=check` pass.

What the split gives up: a rule reads element data through the graph's
API (bounds, ranges), whose members are chosen there; a new kind of
element read takes a column of members and a place in `Touched`. Handles
are checked by the space's generations, not by a brand.

**Columns out of `Graph`.** The window's state is `WindowState`; its
element columns (`Elements`) are owned beside it, each in its own
window-local cell. `Graph<'a>` is a view made per access (`graph::with`,
`peek`): the state and the columns lent together, with `Deref` to the
state, so the column fields and the state's fields borrow apart
(`self.tree` and `self.win.text` at once). Instructions at 1,000 rows
against the commit before: edit +0.8%, mark_10pct +0.25%.

Order: O0 stands alone and pays at once. O1 before anything that uses a
column. O2 before O3–O5, since every stage reads the links. O5 after O4
(layout reads `decl`). O6 last: paint reads every other column.

## 8. Found while measuring

- **Kept lengths' blocks move on every new slot.** `Kept::flip` inserts
  into a block of up to 4,096 lengths (32 KB), so mounting many elements
  moves each block's tail once per element: 149M of filter's 1.51G. It
  replaced one packed vector, which moved everything; a dense column
  moves nothing. O0.
- **Not the frame table: the text measures.** The 2.2 KB a row dhat put
  on `RawVec<Frame>` is craft_flat's per-text measure cache (`Measured`:
  the measure and its last three answers, 136 bytes, the size of a
  `Frame`, so the two growth functions share one symbol). No interning
  table passed 64 entries over 400 rows. About ten texts a row hold one
  each.
- **Resize may have slowed.** `bench_compare` at 1,000 rows, one run each:
  16.3 ms at 9fef889, 20.7 ms at 4cd4dc0, 23.5 ms now. These timings are
  noisy (mount varied 184–305 ms across the same runs); to check under
  callgrind before O5, which changes what resize runs.

## 9. Three hundred bytes a row?

Measured 2026-12-11 (`tests/memory.rs`, `list_costs`, the inbox list;
`MEMORY_LIST_SIZES=1` for the bytes from a 10-row base at 1,000–20,000
rows, growth included; dhat at 20,000 rows):

| What a row costs | Bytes a row |
|---|---:|
| every row mounted, template (25 elements) | 38,862 |
| every row mounted, each its own rules | 41,214 |
| windowed template list (600 px shown), data included | 375–423 |
| the data alone (collection and selection, no rows) | 290–324 |

So a row's 300 bytes is already about what the app's data takes: its
`Msg` (four strings and the struct, ~266 bytes) and the collection's and
selection's entries (~40). A windowed list adds ~100 bytes a row over the
data, nearly all of it the height tree (`Measured` nodes, 79 bytes with
growth, the insert's records 20).

Mounted rows cannot get there. At 25 elements a row, 300 bytes is 12 an
element, and the `links` column alone is 20; the columns of §3.2 put the
floor of a mounted row near 3 KB before its texts' layouts (~3.6 KB).
Getting to 300 means a row off screen is no elements at all:

1. **Rows are keys until shown, by default.** A template list inside a
   scroller mounts only the rows its viewport and a margin show, without
   the app asking (`virtualized` made the default for templates). What
   needs an off-screen row works on keys: focus keeps its row (as V
   does), scrolling to a key, find in page over the data, accessibility
   by list size and position, Tab mounting the next row.
2. **Exact heights without elements.** A template's structure is fixed,
   so a row's height is a function of its condition bits and its texts'
   line counts at the row's width: rows with the same of both have the
   same height. Measure each row's texts once (shaping, then drop the
   layout), keep its height class; lay out one row per class. The
   scrollbar is then exact, not estimated and corrected.
3. **Heights by rank, not in a tree of keys.** The selection keeps the
   order already; the list needs only each rank's height: a `u16` class or
   `u32` height per row in runs of about √n with block sums (the
   `SlotRuns` construct), ~4–6 bytes a row in place of ~100.

With the three, a row costs its data plus ~5–10 bytes: ~300 for this
app. Below that is the data's own: the collection's and selection's
entries (~40 bytes: a sorted index, keys, readers and sources words, a
change log), dense by slot, and what the app stores (its strings).

## 10. Parallelism across the graph

What runs on several threads, how a level of a slot column is written
from several threads at once, and how layout splits its passes.

### 10.1 Before: style alone

Only style resolution split: a level's values (`Grammar::step`) are
computed with `Pool::map` and written into the `resolved` projection on one
thread. At 5,000 rows (`bench_compare`, 4 cores) `CRAFT_THREADS=4` against
`=1` gives mount 1,005 ms against 1,063 (−5%) and leaves every other op
level. That matches the profile: of a 2,000-row run (6.5 G instructions),
`step` is 8.1%, layout is 32% (`Flat::solve` 24%: `propagate_in` 14%,
`solve_all` 10%), so a perfect split of `step` saves at most ~6%.

### 10.2 Writing a level in place

A level of a column (a tree depth, or any set of slots computed from what
the levels above left) is written by `f(slot, &mut out[slot])`. Three ways
were weighed (`craft_planes::Pool`, `tests/scatter.rs`):

- **`each_sorted`, `split_at_mut`.** Slots strictly ascending (a level from
  resolve's `(depth, El)` queue is). The runs cut `out` in order: run `k`
  takes `out[first(k)..end(k)]`, one `split_at_mut` past the last run's
  end and one at its own. Safe code; slots out of order or past `out`
  panic, never alias.
- **`get_disjoint_mut`.** Takes a const `N` of indices or ranges and checks
  them pairwise (O(N²)). A level's size is not known at compile time, so it
  cannot hand out per-slot places. With `N` = runs it amounts to the
  `split_at_mut` chain above, plus the overlap check and a fixed number of
  runs, so it was not used.
- **`each_distinct`, unsafe.** Any order, slots only pairwise distinct:
  each run writes through `out`'s address. Bounds are checked per slot.
  Distinctness is the caller's obligation, proved where the slots come
  from or checked by `each_distinct_checked` (a bit per place). The Verus
  model `reactive/planes/verus/scatter.rs` (13 obligations) proves that
  runs partition the positions, that distinct slots are never handed out
  twice (within a run or across runs), that ascending slots are distinct,
  and that ascending slots cut `out` in order. The partition is also what
  makes `Pool::map`'s `set_len` sound: it now writes into its output's
  spare capacity, with no `Option` per item and no second pass.

Times, ms (best of 15; 1 M-slot column of `u64`; "rounds" is xorshift
rounds of work per slot):

| level | rounds | threads | gather + write | each_sorted | each_distinct | shuffled | shuffled, checked |
|---|---|---|---|---|---|---|---|
| every slot | 1 | 1 | 1.64 | 1.03 | 1.03 | 5.91 | 6.44 |
| every slot | 1 | 4 | 1.45 | 0.41 | 0.40 | 4.38 | 6.49 |
| every slot | 8 | 4 | 2.87 | 1.65 | 1.65 | 2.09 | 3.70 |
| every slot | 64 | 4 | 25.0 | 23.1 | 23.5 | 23.7 | 25.3 |
| every 7th | 1 | 4 | 0.56 | 0.17 | 0.23 | 0.68 | 0.87 |
| every 7th | 8 | 4 | 0.79 | 0.32 | 0.31 | 0.36 | 0.55 |

- In place beats gather-then-write wherever the work per slot is small
  (2–3.5× on 4 threads): the sequential write after the gather is what
  stopped the gather from scaling.
- The unsafe path buys nothing over `split_at_mut` for sorted slots. Its
  only use is slots that cannot be sorted cheaply, and there the scattered
  stores cost more than the threads gain until the work per slot is
  large. A level should be gathered in slot order, and written with
  `each_sorted`.

### 10.3 Layout on several threads

Layout was the stage worth splitting. Three things stopped it, and all
three are done.

1. **`craft_flat::Tree` is `Sync`** (a compile-time assertion at the end
   of `lib.rs`). Its caches are atomics, read and written relaxed:
   - `facts` and `pure_mins` hold a slot's value per slot.
   - `min_contents` holds a value per slot plus a bitmap of the slots set,
     so clearing it costs only what was set. The first version listed the
     set slots under a lock; at mount every text took that lock, and the
     up phase did not scale at all (38 ms on 4 threads against 37 on one).
   - The lists that `broadcast` and `share` fill are thread-locals.
   - `wide` is per-slot flags, plus a map behind a `Lock` that is read
     only where a slot's flag is set.

   A measure is `Arc<dyn Measure + Send + Sync>`, and says whether it may
   run off the solving thread (`any_thread`). craft_ui's measure takes a
   snapshot of a text's block and style (`TextMeasure`, blocks in `Arc`s),
   so it runs on any thread. Where a rule cannot run on a worker (a
   thread-bound measure, a hypothetical layout, `Graph::bound`), the worker
   records a miss and hands its remaining work back, in order, to the
   solving thread. That work is then done as one thread would do it.
2. **Direct-placed `Members` are a slot column.** Keys and values are
   atomics. A direct table stores a stamp in its keys, so clearing it is
   O(1). `Members::put` writes one slot through `&self`, and the solving
   thread lists the first writes afterwards (`adopt`). The tables a
   worker writes (`new`, `done`, `fit`, `folded`, `raised`) are placed
   directly before a split.
3. **The passes split by subtree, not by level.** A level-synchronous
   split (one `Pool` run per depth, results written back on the solving
   thread) made mount slower: 1,235 ms against ~1,000. The cost was one
   barrier per level, and write-backs that moved every slot's cache line
   between cores. Instead, each pass splits at a *fork*:
   - **Up.** The fork is the shallowest depth of `up` with at least
     `max(2·least, 2·threads)` slots. Each worker folds whole subtrees
     under fork slots from the bottom up. The subtrees are disjoint (a
     slot has one parent), so every slot is written by one thread. Above
     the fork, the solving thread folds as before.
   - **Down.** The solving thread gives out down to the fork depth and
     leaves the slots there as a frontier. Workers then give out each
     frontier subtree, start to end. Where the way up found no fork (a
     new window: few slots folded), the way down finds its own: it moves
     the frontier one depth down from the top, then the next, until it
     holds that many slots.

   `CRAFT_THREADS` picks the pool for both style and layout. The fewest
   slots per run is craft_scene's `LEAST` (64). `CRAFT_FLAT_SPLIT=<n>`
   splits every new `Tree` on `n` scoped threads, so the craft_flat suite
   can run split (`tests/split.rs` checks that a split solve matches a
   one-thread solve through edits, a narrower window and a solve from
   scratch).

The bookkeeping around a solve was hashed tables growing one slot at a
time. It now uses tables sized for the slots they will hold
(`Members::for_slots`), and an old size is read only where one axis was
not laid out. That helps on one thread as well. At 5,000 rows it took
`filter`'s solve from 107 to 68 ms on 4 threads.

Solve times, ms (`bench_compare`, 5,000 rows, 4 cores; the solve alone,
from `Flat::solve`):

| solve | slots changed | 1 thread | 4 threads |
|---|---|---|---|
| mount | 125,106 | 81–89 | 51 |
| filter | 79,175 | 86–87 | 66–73 |
| resize | 40,026 | 36–40 | 25 |

`split_times` in craft_flat: a list solved from scratch, best of 7.

| rows | 1 thread | 2 | 4 |
|---|---|---|---|
| 5,000 | 10.7 | 12.9 | 9.7 |
| 50,000 | 117 | 116 | 103 |

Where these solves take their time on 4 threads:

- **The split phases scale.** Up runs ~3.3× faster on 4 threads and down
  ~3.2× (50,000 rows: up 18.3 → 5.7 ms, down 48 → 15).
- **The rest is sequential, and most of it is inherent.**
  - The list node's own fold and broadcast over its 50,000 children:
    shares and offsets are prefix sums.
  - The setup of each pass: walking seeds to their depths, the counting
    sort, and grouping slots by their fork root. This is ~22 ms at 50,000
    rows, and it could be split by a later change.
- **In craft_ui the wall-time gain is small.** Mount is ~1,000 ms, and its
  solve is now ~50 ms of that. CRAFT_THREADS=4 against =1 gives mount −3
  to −8% and filter −3%. The other operations change by less than the
  run-to-run noise (±10% on this machine). The rest of mount is
  sequential on the scene side (`Flat::add`/`build`/`declared`/`apply`)
  and in craft_ui's own build. That is where further gains are.

### 10.4 What was planned (kept for the record)

Layout is the stage worth splitting, and three things stop it today:

1. **`craft_flat::Tree` is `!Sync`.** `fold` and `broadcast` read through
   `RefCell`/`Cell` caches (`facts`, `pure_mins`, `min_contents`,
   `kids_buf`, `share_buf`). They would move to per-run scratch, or become
   columns filled before the level runs.
2. **The engine's tables are shared.** `Members` is one open-addressed
   table per axis: two slots' inserts touch the same `order` and may probe
   the same places. In a solve of most of the tree (direct placement, slot
   = place) they are a dense column plus an order list. The writes of a
   level could go through `each_sorted`, with the order list appended
   after.
3. **The passes are a worklist, not levels.** Up the folds, `up` is already
   sorted deepest first (a counting sort by depth), so a level is a run of
   `up`. Its folds read only deeper (settled) slots and each writes its own
   `fit`/`folded`/`raised`: a level of `each_sorted` once `up`'s runs are
   sorted by slot. Down the broadcasts, a parent's children are given
   their lengths together, and different parents' children are disjoint:
   the same, by depth.

The order: make `fold`/`broadcast` `Sync` (1), then direct-placed
`Members` as a slot column (2), then levels (3) in `solve_all` first (a
mount: the whole tree, every level wide), then `propagate_in` where a level
is wider than `CRAFT_PAR_LEAST`. A list's rows are one wide level each
(1,000 rows: 1,000 folds of the same shape), which is where 4 threads would
show. Expected at most: layout's 32% of mount at ~3× on 4 cores, about
−20% of mount wall time.
