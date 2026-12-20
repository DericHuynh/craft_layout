# craft_diff: a content-aware diff on craft_planes

A line diff that knows about moves and about what changed within a line,
kept through edits on craft_planes families, with a command line
(`craft-diff`) that works as git's external diff and speaks OSC 1717 v1 to
lazygit.

The core is `no_std` with `alloc`. The `std` feature (on by default) adds
the command line. The `syntax` feature adds the structural diff on
craft_syntax (see "Structural diff").

## The diff

- **Lines** (`src/lines.rs`, `src/anchors.rs`). A line occurring exactly
  once on each side is a *unique pair*. A pair that no other pair crosses
  is followed by a *cut*. Between cuts, a longest rising subsequence of
  the pairs (patience sorting) gives the *anchors*. Between anchors, the
  histogram diff matches the rarest common lines first
  (`src/histogram.rs`). Where no line is rare enough, it falls back to
  Myers' O(ND) diff in linear space (`src/myers.rs`). A line's bytes
  include its newline, so a missing final newline or a CRLF line differs
  as it does for git.
- **Moves** (`src/moves.rs`). Within a run of changed lines, two
  neighbours that say enough (8 bytes that are not whitespace) form a
  *gram*, and so does one long line (20) on its own. A changed line is
  *moved* when a gram covering it also occurs among the other side's
  changed lines. A block moved intact is reported as moved throughout. A
  recurring blank line or brace is not.
- **Within lines** (`src/intraline.rs`, `src/atoms.rs`). In each changed
  region, deleted lines are paired with added lines in order, by how much
  of them stayed (a small dynamic program). Lines sharing under 40% of
  their bytes are not paired. A pair is diffed by *atoms*, and only the
  atoms that changed are painted. Atoms come from a pluggable source (the
  `Atoms` trait: text, byte range and a node path). The fallback, `Words`,
  cuts words, whitespace runs and single punctuation.
- **Patch space** (`src/patch.rs`). Hunks as `git diff -U0` writes them,
  with git's arithmetic: a side with no lines in a hunk names the line
  before it, and the `,1` count is left out. `parse_git` reads git's own
  patch. `PatchMap` gives each line's identity in a patch (see OSC 1717
  below).
- **Rows** (`src/rows.rs`). `layout` cuts a diff into shown regions
  (changes, `context` lines around them, and any lines forced into view).
  Each region holds `Row`s with a kind (`Same`, `Deleted`, `Added`), the
  old and new line, a moved flag, and the changed byte spans of a paired
  line. `side_by_side` pairs the rows into two columns. This is the model
  a view draws, and the renderer draws it too.

## Incremental: documents as families, the diff as Members

`Engine` (`src/engine.rs`) holds two documents. Each is an `Order` of
keyed lines (`src/order.rs`): place-to-key and key-to-place in
O(log n + block), splices, and a splice log of `Splice::Out(i)` and
`Splice::In(i, key)`. This is the shape craft_ui's virtual lists replay.
Per line, the engine keeps:

- its partner on the other side;
- whether it anchors;
- whether a cut follows it;
- its move grams;
- whether it moved.

`LiveDiff` (`src/live.rs`) mirrors the engine into a craft_planes `Cx`:

- `before` and `after` are `Keyed<u64, String>` collections of the lines,
  by key;
- `changed_before`, `changed_after` and `moved` are `Members<u64,
  LineSet>`.

A row that asks `live.changed_after.is(cx, &key)` reruns only when its own
key's answer flips.

`LineSet` (`src/set.rs`) is a persistent treap whose priorities are hashes
of the keys. A set therefore has one shape whatever its history:

- copying a version costs a pointer;
- an edit copies one path;
- comparing a version with the last one (what `Members` does on every
  settle) walks only where the two stop sharing nodes.

An edit (`splice`) is diffed again only where it can matter:

1. The lines that go out and come in update each content's count per side
   (a count and an xor of keys, so a content's sole key is known in O(1)).
   A content whose unique pair appeared or vanished is a dirty point, and
   so is the splice.
2. Around each point, the engine takes the nearest cuts that no new pair
   crosses. Removing a pair never uncuts anything, and a new pair uncuts
   only what it crosses, so those cuts still stand. The segments between
   them, and their anchors, are computed again.
3. Around each window, the engine takes the nearest anchors that did not
   change. The gaps between them are diffed again, and their move grams
   are counted again. A gram whose count on one side goes to or from zero
   rechecks the lines it covers on the other side, wherever they are.

The result equals the diff from scratch. `tests/incremental.rs` checks
the matching, the moves and the three sets after each of 7,200 random
edits by default (`SEEDS=3000`: 180,000). The edits are inserts, deletes,
replacements, moved blocks, and lines copied across, which make and break
unique pairs. The same file checks that rows reading the `Members` rerun
exactly when their answer flips, and that a one-line edit in a 20,000-line
file re-diffs a handful of lines.

A file with no unique lines has no cuts. There an edit diffs the whole
file again: correct, but not faster.

`cargo run --release --example bench` (100,000 lines, a line replaced at
a random place, median of 200):

| | time |
|---|---:|
| engine splice (6.6 lines re-diffed per edit) | 8.2 µs |
| line diff from scratch (lines already interned) | 2.66 ms (323x) |
| engine rebuilt from scratch | 128 ms (15,500x) |
| splice through a `LiveDiff`, 2,000 rows reading `Members` | 38 µs |

## Command line

```text
craft-diff [options] BEFORE AFTER
craft-diff [options] PATH OLD-FILE OLD-HEX OLD-MODE NEW-FILE NEW-HEX NEW-MODE [NEW-PATH INFO]
craft-diff git configure [--write] [--local]
```

The second form is how git calls an external diff: seven arguments, or
nine for a rename (the eighth is the new path). One argument is an
unmerged path.

Options:

- `--side-by-side` (`-s`);
- `--width N` (otherwise `COLUMNS`, then the terminal, then 120);
- `--color[=always|never|auto]` and `--no-color` (on by default when
  standard output is a terminal);
- `-U N` (context lines, 3 by default);
- `--syntax` / `--no-syntax` (built with the `syntax` feature: the
  structural diff marks only the truly changed tokens; on by default for
  `.rs` and `.json`).

Output is stacked (one column, deletions before additions) or side by
side. Each half wraps its own long lines. Tabs go to the next multiple of
4. Wide characters count as one column.

`craft-diff git configure` prints the `git config` lines that make
`git difftool` use it (`diff.tool`, `difftool.craft-diff.cmd`,
`difftool.prompt`). It also shows how to set it as `diff.external` and as
lazygit's `externalDiffCommand`. It writes nothing unless given `--write`
(`--global` by default, `--local` for the repository).

## OSC 1717 v1

lazygit sets `OSC1717=V1` for the diff renderer it runs. It reads each
row's records to learn which diff line the row shows (lazygit
`pkg/gocui/escape.go`, `pkg/gui/controllers/helpers/diff_line_parser.go`).

- **Negotiation.** Records are written only when `OSC1717`, split on
  commas with items trimmed, contains `V1`. Otherwise the output is byte
  for byte the plain output (tested against unset, `V2`, empty, `v1`,
  `V10`).
- **Handshake.** `ESC ] 1717 ; 1 ESC \` comes first on every path that
  writes anything: diffs, errors, binary notices, the unmerged notice, and
  `git configure`.
- **Records.** `ESC ] 1717 ; 1 ; TYPE ; NEW ; OLD ; FILE ESC \` is the
  first bytes of its row, before any colour or gutter:
  - `f`: the file header (no NEW);
  - `h`: the heading of each shown region, with the region's first new
    line, in the after column when side by side;
  - `c`, `a`, `d`: lines.

  A stacked row showing the same context line on both sides carries one
  `c`. A row whose two lines git sees differently carries both records.
  Side by side, each half starts with its own record, and each wrapped
  part of a half repeats it. Blank halves and decorative rows carry none.
- **Lines are named as git's patch has them, not as this diff paints
  them.** lazygit stages from git's patch. The command runs
  `git diff --no-index --no-ext-diff --no-color --no-textconv -U0 --inter-hunk-context=0 -- OLD NEW`
  in the working directory, with `GIT_EXTERNAL_DIFF`, `GIT_DIFF_OPTS` and
  `OSC1717` removed. Then:
  - before line git deletes: `d`, NEW being the after line it stands
    before (the hunk's first after line, or the header's start plus one
    for a hunk that only deletes; 0 in an empty after file);
  - after line git adds: `a`;
  - any other line: `c`, with the line across from it.

  When records are on, the shown regions widen to include every line git
  changes, so each has a row. This covers lines this diff calls moved or
  matched differently.
- **No record beats a wrong one.** If git is missing, fails, calls back
  into craft-diff, or writes a patch that does not fit the files' line
  counts, the output has the handshake and the `f` records only. The
  callback is detected by `CRAFT_DIFF_GIT_PROBE`, set for git's run; a
  craft-diff started with it writes nothing and exits 125.
- **FILE** is the path git named: argument 1 of the seven, the new path of
  the nine, the after path of two. A path that holds a control character
  or is not UTF-8 gets no records, only the handshake.

Tests:

- `tests/git.rs` renders random pairs (CRLF lines, files with and without
  a final newline, moves) stacked and side by side at random widths. It
  reads the output back with a Rust port of lazygit's
  `parseDiffLineMetadata` and record handling (`tests/support/lazygit.rs`).
  Every record must parse and name the file. Every `d`, `a` and `c` must
  agree with git's `-U0` hunk headers, worked out independently. Every
  line git changes must have a row.
- `tests/git.rs` also covers edge cases: empty files on either side, a
  final newline added or dropped, CRLF, deletions at the top, middle and
  end, and a move. It checks renames (nine arguments), plain output
  without `V1`, and a run without git.
- The crate's own patch space is checked against git. On random pairs
  where git's matching equals this crate's (194 of 200), the `-U0` text is
  git's byte for byte, and records rendered from either patch are
  identical.
- `tests/cli.rs` runs the command as git's real external diff (a change
  and a rename in a repository). It also checks errors, binary files,
  unnameable paths, wrapping, colour, `git configure` and the probe.

## Structural diff (feature `syntax`)

`src/syntax/` makes the diff syntax-aware on craft_syntax (`wt/syntax`).
It is behind the `syntax` feature, so the default build has no parser.
Build the command with `--features syntax` for `--syntax`. The core stays
`no_std` with `alloc`.

### Algorithm: line anchors first, a tree diff inside changed regions

Three designs were weighed:

- **Dijkstra over both trees' nodes, as difftastic does.** It finds the
  cheapest edit path. But its cost grows with the product of the region
  sizes, and it has no natural unit to reuse after an edit.
- **GumTree's whole-file top-down and bottom-up matching.** It is good at
  moves. But it matches the whole tree every time, and its bottom-up phase
  (similarity of descendants) is quadratic in the worst case.
- **A hybrid** (chosen). The canonical line diff already exists, is kept
  through edits, and is exact where lines are equal. Its hunks cut a
  file's changes into small regions, so a tree diff runs only inside them:

1. **Regions.** Each hunk's bytes are widened to whole tokens, since a
   block comment or string can reach past a changed line. Hunks whose
   widened bytes overlap form a *group*. A group's *roots* are the
   largest nodes lying wholly inside its bytes (`flat.rs`). Only the two
   edges of the range are walked, using `Node::children_from`.
2. **Subtrees, top down** (GumTree's first phase). Each node carries a
   content hash: its kind and its children's hashes, or for a token its
   kind and text. Whitespace is padding, outside every node, so
   reindenting or rewrapping leaves hashes as they were. Comments are
   tokens (extras), so they count. From the tallest down, nodes of equal
   height and hash are matched, in document order where a hash recurs.
   An unmatched node opens its children. Only subtrees of 8 bytes or more
   are matched this way.
3. **In place or moved.** The heaviest set of matched subtrees in the
   same order on both sides (a weighted longest rising subsequence) stays
   in place. The rest moved.
4. **Tokens.** Between the subtrees in place, the remaining tokens are
   matched by kind and text with Myers' diff. A run of such matches
   lighter than 3 bytes, with changes on both of its ends (a lone `.` or
   `,` between edits), is dropped.
5. **Brackets as pairs.** A `(`, `[` or `{` stays matched only if its
   node's closing bracket goes to the closing bracket of the node its
   partner opens. If one unmatches, both do. A bracket whose node
   straddles the region's edge stays matched only to a bracket of the
   same role that straddles too. This runs until nothing changes.
6. **Within tokens.** A changed named token that replaced one of the same
   kind, both of several words (a comment, a string), is diffed by words,
   so only the changed words are marked.
7. **Moves across groups.** Over what no group matched (the largest
   subtrees all of whose tokens changed, on both sides, in all groups),
   step 2 runs again. A match is a move: a function moved into an `impl`
   and reindented is the same subtree. A lone token counts as moved at 20
   bytes, as a line does in `moves.rs`.

The result (`Structure`) lists, per side, each token that changed or
moved: its node id, its bytes, and the changed words where only some
changed.

### Guarantees

- **Never marks outside the line diff.** Every marked token touches a line
  the line diff changed, because tokens on unchanged lines are never
  looked at. So it marks a subset of the line diff's changed lines plus
  moves (checked on the corpus).
- **Formatting is not a change.** Reindenting and rewrapping mark nothing.
  This holds on crafted cases, and on 40 real files each reindented and
  rewrapped at every comma: no token is marked, not even as moved.
- **Brackets go in pairs.** Within a region, both brackets of a node are
  marked alike. This was checked over 16,105 bracket pairs in the corpus.
- **Rows and OSC 1717 are untouched.** The structural diff changes only
  each changed row's spans. A line that is only reindented shows as
  changed with nothing marked. A line whose tokens all moved is marked
  moved. `layout_with` lays out the same rows as `layout`, and lines are
  still paired by words. So the records are byte for byte those without
  syntax, row for row, stacked and side by side, and every line git
  changes still has a row (`tests/structural_git.rs`, 200 renderings of
  real changes checked against git).

### Incremental

`LiveSyntax` (`syntax/live.rs`) holds two craft_syntax documents and a
`LiveDiff`. An edit is a byte splice of one side. It works in four steps:

1. The document parses again, reusing every subtree the edit left alone,
   which keep their node ids.
2. The whole lines the edit touched are spliced into the line engine.
3. The hunks are read from the line engine's changed sets
   (`Engine::hunks`, O(changed lines · log n)).
4. The `Matcher` caches each group's local diff by its root ids. A node
   id names an immutable subtree, so equal roots mean an equal local
   diff, and only groups the edit reached are matched again. Moves across
   groups are found again from what the groups left.

The answers are `Members` over `LineSet`s, each changed by its difference
from the last version:

- `changed[side]` and `moved[side]`: tokens, by node id;
- `changed_lines[side]`: line keys holding a token that truly changed.

A row asking about its own token or line reruns only when that answer
flips.

**Oracle.** `tests/structural_incremental.rs` runs random edits of either
side, Rust and JSON: 3,200 edits by default (`SEEDS=` for more). After
each edit it checks:

- the structure equals the diff from scratch of the two texts;
- `Engine::hunks` equals `LineDiff::hunks`;
- the line starts are right;
- every marked token is in its set, and no other token is in any set;
- rows reading `changed_lines` rerun exactly when their answer flips.

### Numbers

**Corpus** (`tests/structural_corpus.rs`): 300 before/after pairs of real
Rust files, from this repository's history (`ui/src/*.rs`, via `git log`
and `git cat-file`). All of them parse without errors.

| | |
|---|---:|
| tokens on changed lines (a line diff marks them all) | 148,473 |
| tokens the structural diff marks changed | 93,223 (62.8%) |
| tokens it marks moved | 5,072 (3.4%) |
| non-blank bytes painted: whole changed lines | 534,732 |
| painted by the word diff of paired lines (before) | 386,728 (72.3%) |
| painted by the structural diff | 372,220 (69.6%) |

Row by row, the structural diff paints less on 1,086 changed rows. The
word diff paints less on 760. Those are mostly where it keeps a stray `(`,
`.` or `}` matched to an unrelated token. The structural diff refuses
these on purpose: a new call's brackets are a pair, and a lone dot
between edits is not kept.

**Keystroke** (`cargo run --release --features syntax --example
structural_bench`). The file is 20,066 lines (831 KB) of this repository's
Rust. The after side has one line in 400 edited, which gives 51 groups.
Each keystroke types or deletes a letter at a random place of the after
side. Median of 400:

| | time |
|---|---:|
| keystroke through `LiveSyntax::edit` (1.5 groups and 97 tokens matched again per edit) | 1.5 ms |
| of which craft_syntax's reparse alone | 1.07 ms |
| from scratch: parse both, line diff, structural diff | 125 to 144 ms (about 85x) |
| structural diff alone from scratch, trees given | 0.55 ms |
| structural diff with every group cached (a pass's fixed cost) | 0.14 ms |

### Pieces

- `syntax/flat.rs`: roots of a byte range, subtrees as arrays, hashes,
  bracket pairs.
- `syntax/matching.rs`: the local diff (steps 2 to 6) and moves across
  groups (step 7).
- `syntax/structure.rs`: `Matcher` (groups, cache), `Structure`, and
  `Lines`, its answers for `layout_with`.
- `syntax/atoms.rs`: `SyntaxAtoms`, the `Atoms` source from syntax
  leaves. Each token is cut to the line and carries its node path; the
  gaps between tokens carry none.
- `syntax/live.rs`: `LiveSyntax`.
- `rows.rs`: `LineSpans` / `Finer` (a finer answer per changed line),
  `layout_with`, and `Row::paired`. Side by side now pairs by `paired`
  rather than by spans.
- `engine.rs`: `Engine::hunks`.
- `cli.rs`: `--syntax`, on by default for `.rs` and `.json` (the name git
  gives, else the after path), and `--no-syntax`. Without the feature,
  `--syntax` is noted on standard error and ignored.

### Not yet

- A pass re-walks every group's roots and finds moves across groups
  again: 0.14 ms for 51 groups. Caching the moves by the groups' leftover
  hashes would make that proportional to the groups an edit reached.
- A group is matched again whole when any of its roots changed. A large
  rewritten region (thousands of lines) costs its full local diff on each
  keystroke in it.
- `LiveSyntax` keeps line starts in a vector (O(lines) per edit). The
  document's own text edit is O(bytes) anyway.
- Matching ignores GumTree's bottom-up phase (containers matched by the
  share of their matched descendants). Renamed containers fall to the
  token diff, which marks just the renamed tokens.
- Only `(`, `[` and `{` are pairs. Generics' `<` `>` and closures' `|` `|`
  are tokens like any other.

## craft_planes notes

- `Order` and its splice log live in craft_ui (`ui/src/rx/lists.rs`, the
  `Order` trait, `Splice`, `Log`), not in craft_planes. This crate has its
  own `Order` with the same `Splice` shape. Moving craft_ui's into
  craft_planes would let both share one.
- `Members` compares the new set with its last copy on every settle (the
  listed walk or `==`). A `BTreeSet` source costs a full copy and a full
  comparison per edit. `LineSet` avoids both, but a persistent set in
  craft_planes, or a `Members` fed by a delta, would serve any large
  selection.
