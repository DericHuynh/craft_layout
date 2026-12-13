# Hole components: templates as structure plus holes

> **Status.** Proposed design, not built. It answers roadmap item R4
> ("template rows share layout and paint records", `ui/ROADMAP.md` §1)
> and folds in T1 (nested regions in a template) and T2 (components as
> templates). Figures marked *estimate* are not measured yet.

A template's rows today share their rules but not their elements: every
row is about 25–28 elements, each with its own record in every stage. This
design makes a row the template's structure plus the values of its
*holes* (the points where rows can differ). Layout and paint are memoized
per subtree of the template, keyed by the hole values that subtree reads,
so variations combine by composition and nothing is copied on write.

## 1. The problem, measured

`ui/tests/memory.rs`, `list_costs`, the inbox list (2026-12-13, rows
mounted 500 against 1,000):

| What a row costs | Bytes a row |
|---|---:|
| every row mounted, its own rules | 23,543 |
| every row mounted, template | 17,865 |
| windowed template (600 px shown) | 90 over the data |

Where a template row's bytes go (`MEMORY_SITES=1 MEMORY_RAW=1`, 2,000
rows, the largest entries):

| Record | Bytes a row |
|---|---:|
| craft_ui's `Node` (`Elements::add`) | ~3,340 |
| the rectangle record: engine corner and size (`Placed`) | ~1,570 |
| craft_flat measured texts (`Measured`) | ~1,460 |
| the rectangle record: published bases | ~1,310 |
| craft_flat caches, slot lengths, item and frame ids | ~3,000 |
| space links, scene columns (`Measured`, `Styled`, `Resolved`), keys | ~2,000 |

Every row pays for every element in every stage. The template already
knows that each of its elements has the same kind, the same static style
and the same handlers in every row (`rx::template::Site`); only a few
bindings per row differ. Nothing below the rules uses that.

Shrinking each element's record does not get a mounted row under the 4 KB
target: at about 28 elements that is ~145 bytes an element, and the links
column alone is 20 (`OWNERSHIP.md` §9 puts the floor for a mounted row
near 3 KB before its texts' layouts).

## 2. The idea

A row is never a copy of the tree, so there is nothing to copy on write.

- **The template** is the static tree, compiled once (it is already:
  `compile`, `Site`).
- **A hole** is a typed point where rows may differ.
- **A row** is a record of hole values: bits, interned ids and text
  handles.
- **Layout and paint** are functions of (template subtree, the hole
  values it reads, the space it is given), memoized and hash-consed. A
  row's layout is a handful of references to shared fragments plus
  offsets.
- **An element inside a row** is an address, (row, site path), made into
  a real element only while something needs one.

## 3. Holes

What a template can vary per row, and the value a row stores for it:

| In code | Hole | Row stores |
|---|---|---|
| `style_with(move \|cx, s\| ...)`, `.when(...)` | style | an interned style id: the closure's result, not the closure |
| a flag or value binding (`Bind::Flag`, `Bind::Value`) | flag / value | a bit, or a small interned value |
| `text(move \|cx\| ...)` | text | a shared text-block handle (F3) and its measured size |
| `show(cond, a, b)` inside a template | choice | an index into the alternatives' sub-templates |
| `for_each` inside a template | list | a list of sub-rows of a sub-template (the same model, nested) |
| a component used inside a template | nested template | its props, as holes computed from the parent row's holes |

Holes are found at compile time, the same walk that builds `Site`s today.
Each site records which holes it reads. Each subtree's *reads* are the
union of its sites' reads and its children's reads. The set is static.

A row's record is packed: flags and choice indices in a bit word, style
ids as `u16`/`u32`, text handles as one word each. For the inbox row that
is ~6 flags, ~3 style holes and 5 texts: ~40–60 bytes *(estimate)*.

Values that are not from a small set (a per-row width, a computed colour)
are still holes. They key only the subtree that reads them (§7).

## 4. Fragments: layout shared by subtree

A **fragment** is the layout of one template subtree under one key:

```
key(subtree) = (subtree id,
                the values of the holes the subtree reads,
                the measured sizes of its texts, as the subtree's layout reads them,
                the space it is given: width, and height where it is bounded)
```

A fragment holds its size, its baseline, and for each child subtree the
child's fragment id and offset. Fragments are hash-consed in a table per
template: two rows whose subtree has the same key share one fragment.

**Why classes do not multiply.** A key holds only the holes *that subtree*
reads:

- the avatar reads nothing per row: one fragment for every row;
- the tags row reads three tag flags: at most 8 fragments;
- the sender line reads the unread flag and two texts' line counts: a
  few fragments;
- the row reads its children's fragment ids: one fragment per distinct
  combination that occurs, not per row.

Eight tag variants and two unread variants make 8 + 2 small fragments and
at most 16 row fragments, each a few words (child ids and offsets). They
do not make 16 copies of a 28-element tree. In general the number of
fragments is bounded by the combinations that actually occur, and each
level stores only its own few words.

**Texts.** Almost every text differs per row, but a parent's layout reads
only a text's measured size. In a column of fixed width that is its line
count and the widest line where the parent shrinks to fit. The key holds
those, not the content. The shaped text stays per row, as it is today,
and identical strings already share one block (F3).

**Laying out a row.** Walk the template bottom-up from the row's hole
values. At each subtree build its key, look it up, and lay it out only
on a miss. A list then places each row as one item of the size of its
row fragment. craft_flat sees one node per row, not 28.

**Cross-row dependence.** Where a row's layout reads something shared
across rows (grid tracks sized to every row's content, a column of
aligned baselines), the shared value is part of the key. When it changes,
every row's key changes and fragments are relaid. The relayout is per
distinct fragment, not per row.

## 5. Paint

A fragment's paint (its segments: boxes, borders, icons, text runs
positioned in the fragment) is interned with the fragment. A row's paint
is its row fragment's paint at the row's offset, with its own texts drawn
into their text slots.

- **Damage.** A row whose hole changes damages its rectangle. The fragment
  path above the hole tells which part.
- **Moves.** Rows already move whole (the one move mechanism: `Move`,
  `apply_move`, runs). Nothing changes there.
- **Culling** is by row: a row off screen draws nothing and costs only
  its record.

## 6. Identity: elements on demand

Inside a row, an element is the address (row, site path), not a slot.
Most of the time nothing asks for more. An element is **made real**, with
an `El` and an entry in `Elements`, while one of these holds:

- it is focused, hovered, pressed or captures the pointer;
- a rule reads its bounds, scroll range or state (geometry members);
- devtools inspect it, or the accessibility tree is walked into its row
  (a screen reader in the list);
- it runs a transition.

A real element is an overlay entry keyed by its address. It reads its
style and geometry from the row's fragments, so it holds no copy of them.
When the last reason ends, the entry goes. Hit testing walks fragments to
an address, then makes the element real if the event needs one (handlers
are per site and already run as their row's: `rx::InRow`).

## 7. Edits never copy

- **A data change** updates the row's hole values (the row table already
  delivers per row: `put_member`, `fan_out`). The keys change only on the
  path from that hole's site to the template's root, about 5 levels for
  the inbox row. Each level finds an existing fragment or makes one, which
  later rows can share.
- **A per-row value with no small set of values** (a width from data)
  keys only its subtree. The rest of the row still shares. Cost grows with
  how much of the row varies; there is no cliff.
- **A row added or removed** adds or drops a record and its references.
  Fragments are reference-counted and dropped with their last row.

## 8. Nested structure and components (T1, T2)

- **`show` inside a template** is a choice hole over sub-templates: the
  subtree's key holds the index, and each alternative has its own
  fragments.
- **`for_each` inside a template** is a list hole: a list of sub-rows of a
  sub-template, each a record of its own holes. The containing subtree's
  key holds its children's fragment ids in order. Long nested lists use
  runs, as top-level lists do.
- **A component** compiles to a template. Used inside another template, it
  is a nested site whose props are holes computed from the parent's
  holes. Its fragments are shared across every use of the component, not
  only across rows of one list.

So T1 and T2 stop being separate features: they are the choice, list and
nested-template holes.

## 9. Where sharing degrades

| Case | What happens |
|---|---|
| a value that differs on every row | its subtree has one fragment per row; the rest shares |
| a style closure returning many distinct styles | one fragment per distinct style; intern keeps them equal when equal |
| layout read across rows (auto grid tracks) | the shared value is in every key; a change relays every distinct fragment |
| a rule that reads its own element's bounds | that element is made real while read |
| a transition, `id`, `node_ref`, scrolling or canvas in a row | not shareable today (`shareable`); the row falls back to elements of its own, as now |

The fallback keeps every app correct. Sharing is an optimization the
compiler takes where the template allows it.

## 10. What changes in the code

| Area | Today | With holes |
|---|---|---|
| `rx::template` | `Site`s compiled once; `instantiate` makes 28 elements per row | sites record the holes they read; a row is a record in the row table, with no elements |
| craft_planes `rows.rs` | members per (site, row) deliver to elements | members deliver to the row record's hole values |
| craft_scene | an `Own` record and resolved style per element | resolved style per (site, style hole value), interned |
| craft_flat | one node per element | one node per row; fragments laid out by the scene with craft_flat as the solver for a subtree (F5) |
| `Rects` | a base and `Placed` per slot | a rectangle per row; an element's rectangle is its row's offset plus its fragment path |
| paint (`frame`) | a segment per element | a segment list per fragment, drawn at the row's offset |
| `Elements`, focus, hit testing, a11y, `Touched` | keyed by `El` | keyed by `El` or by (row, site path); made real on demand |
| frame oracle checker | compares elements | expands each row through its fragments and compares as now |
| Verus (`ui/proofs/repaint.rs`) | repaint over elements | add: a row drawn from its fragments equals the row expanded |

## 11. Steps, each measured before the next

1. **Hole analysis.** At compile, record each site's holes and each
   subtree's reads; dump them for the inbox and the gallery's templates.
   Check: the analysis matches a hand count for the inbox row; no runtime
   change.
2. **Layout fragments beside elements.** Lay out rows through fragments
   *as well as* through elements, and compare every rectangle (an oracle,
   as `CRAFT_SCENE_STYLE=check` did for style). Check: equal rectangles
   across the oracle suites; fragment counts and hit rate printed.
3. **Rows without elements.** `instantiate` stops making elements for
   shareable templates; geometry, paint and hit testing read fragments;
   elements are made real on demand. Check: suites green in normal, check
   and audit; bytes a row and mount time measured.
4. **Paint by fragment.** Segments per fragment; the frame checker expands
   rows. Check: gallery fuzz and frame checker green; the Verus lemma
   verifies.
5. **Choice, list and nested-template holes** (T1, T2). Check: the gallery
   pages that nest regions in templates mount through holes; their tests
   pass.

Each step lands separately with green suites, as A1–A4 did.

**Step 1, done (2026-12-13).** `rx::holes`: with `record_holes(true)`,
each template compiled is analysed (`TemplateHoles`: its sites in
preorder, each site's own holes with whether a value can change layout or
paint, and each subtree's reads), and each list whose rows are built on
their own (`ForEach::row`) is listed with whether its first row could be
a template's, and if not, the first reason. Off, nothing is analysed and
rows are made as before. Two changes came with it:

- `label("...")` and `Text::element` make a `TextRule::Fixed` text, built
  as before but known not to vary, so a template's constant labels are not
  holes.
- `shareable` gives its reason (`unshareable`).

The inbox row (`ui/tests/holes.rs`) matches the hand count: 25 sites,
11 holes (5 texts, 6 styles), all of them layout holes; 6 fixed labels;
11 subtrees that read no hole (the spacer, the six labels, the buttons
row and its three buttons), so they would be laid out once for every
row. A tag's subtree reads one hole and the tags row three, so the tags
row has at most 8 fragments.

The gallery (`ui/gallery/tests/holes.rs`) has no templates: all 19 of
its lists (25 mounted, some nested in other lists' rows) build their rows
on their own. 8 could be templates as they stand. What keeps the other 11
from being shared:

| Reason | Lists |
|---|---:|
| a per-row `id` | 5 |
| a component, region or scope in the row | 4 |
| its bounds or node read | 1 |
| a canvas or flash | 1 |

A per-row `id` is the commonest. In the hole model it is a hole whose
value comes from the row's key, so step 3 should take ids as holes. A
component or region in a row is T1/T2 (§8).

**Step 2, done (2026-12-13).** `rx::holes::check_fragments(true)` keeps
each template's rows; `fragments(text_sizes)` keys every subtree of every
row as §4 says (its layout holes' values: a style hole by its resolved,
interned style; a text hole by its laid-out size; and the size its root
was given), lays the subtree's rectangles out relative to its root, and
reports two subtrees with one key laid out differently. It reads the
elements as laid out; nothing is laid out twice.

Measured on the inbox (`ui/tests/holes.rs`, 60 rows of 25 sites):

| | |
|---|---:|
| mismatches | 0 |
| row fragments (distinct keys of whole rows) | 60 |
| fragments over every subtree | 284 (for 1,500 elements) |
| subtrees found, not laid out | 66% |

Every row is its own row fragment: the sender's and the time's widths
differ row to row and place what follows them. Below the row, sharing
holds: the avatar, labels, buttons and tags are a few fragments for all
rows. A key without text sizes is caught (`a_key_without_text_sizes_is_
caught`), and wrapping texts key by their size (30 rows of 7 lengths: 7
row fragments).

What it means for step 3: a row's own fragment is about its texts, so a
row that is not shown still needs its texts measured; what it does not
need is elements. The shared fragments are the 66%.

**Found on the way: messages and the locale.** A `label(M::..)` was
translated when built and never again: a live locale change left it in
the old language, in templates and out. A message's `Text` now keeps a
way to translate it again (`Text::translated`), and a fixed message's
rule follows the locale (`element::fixed_text`). The analysis marks such
sites (`SiteHoles::message`): the same in every row, not in every locale.
It is translated again when the locale changes (`Env::Settings`) or the
strings do (`Env::App`: `Installed<M>` or a window's `env::Messages<M>`),
and only then; the styles given to its arguments (`style_arg`) move to
where the new translation puts them.
Tests: `a_locale_change_reaches_a_templates_messages`,
`a_locale_change_reaches_a_plain_label`,
`a_styled_argument_keeps_its_style_in_a_new_language`.

**Step 3, done (2026-12-13).** A long template list mounts only the rows
near the window; the rest are keys with heights. When a template list of
at least `rows_shown_from` rows (default 1,000) mounts into a plain
column (no wrap, no gap, rows stretched, start-justified, not reversed)
and has no presence, it follows the window (`virtual_list::follow`): the
`Window` of `virtual_list` keeps the rows outside it as heights in its
`Measured` tree, the container takes the tree's total height so the
page scrolls as though every row were there, and the window is the part
of the container the window shows (`Env::Window`, the window's size kept
window-local so a rule may read it). Rows not yet measured are measured
in sweeps of `max(256, n/8)`: mounted by rekeying the rows already there
(a step 2 fragment: a row is its texts, the rest is shared), measured
after two rounds, and let go. Any other list, and every short one,
mounts every row as before.

Tests (`ui/tests/rows_shown.rs`) lay the same list out twice, every row
mounted and rows shown, and compare every shown row's rectangle: at the
top, middle and end; after edits outside the window; after a resize. A
short list and a grid still mount every row. A 1,000-row list mounts
65 elements where every row mounted is 10,677, with the same layout.

## 12. Expected results *(estimates)*

| | Today | With holes |
|---|---:|---:|
| inbox template row, bytes | 17,865 | 150–400 plus the data |
| layout nodes at 5,000 rows | ~140,000 | ~5,000 rows plus a few hundred fragments |
| mount at 5,000 rows | ~350 ms | the rows' records and texts; distinct fragments laid out once |
| one row's data edit | its changed elements relaid | ~5 key lookups, a fragment made on a miss |

The 4 KB target of `ROADMAP.md` §2 would be met with room left over.

## 13. Risks and open questions

- **Element-keyed APIs.** Focus, hit testing, accessibility, `Touched`,
  devtools and the checker all take the (row, site path) address. This is
  the bulk of the work. Doing it once, as one make-real mechanism, is the
  point of §6.
- **Accessibility.** A screen reader walking a long list makes its
  elements real as it goes. List size and position come from the row
  table (as windowed lists do now).
- **Key cost.** Building a key per subtree per row on mount is hashing
  instead of layout. It must be cheaper than the layout it saves. Step 2
  measures the hit rate before step 3 removes anything.
- **Fragment churn.** A template whose holes take values that rarely repeat
  makes a fragment per row and gains nothing. Fragments should be counted
  per template, and the template falls back to elements past a ratio.
- **Rules reading an element's bounds.** These keep elements real for as
  long as they read. A list where every row reads its bounds gains little
  (`tests/geometry_readers.rs` is that case).
- **Text measurement.** A key holds a text's line count at a width, which
  means measuring the text first. That stays per row; only shaping is
  shared.
- **Open:** whether craft_flat lays out a fragment as a small tree of its
  own, or the scene composes fragments above craft_flat with one node per
  row. Step 2 can try both.

## 14. Relation to the other routes

- **Virtualized by default** (`OWNERSHIP.md` §9, step 1): a template list
  in a bounded scroller mounts only what shows. It costs ~90 bytes a row
  over the data today and is independent of this design. Holes cover the
  lists that must be mounted whole, and make a mounted row cheap enough
  that virtualization becomes a choice, not a requirement.
- **A smaller element record** (A5's declaration column, the scene's `Own`
  folded into `Elements`): useful for elements outside templates, which
  this design does not change. It brings a template row to ~9–11 KB
  *(estimate)*, not under 4 KB.
