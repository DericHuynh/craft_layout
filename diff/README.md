# craft_diff: a content-aware diff on craft_planes

A line diff that knows about moves and about what changed within a line,
kept through edits on craft_planes families, with a command line
(`craft-diff`) that works as git's external diff and speaks OSC 1717 v1 to
lazygit.

The core is `no_std` with `alloc`. The `std` feature (on by default) adds
the command line.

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
- `-U N` (context lines, 3 by default).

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

## Where syntax attaches

The diff will become syntax-aware on craft_syntax, the tree-sitter-like
engine being built at `wt/syntax`. It will plug in at three places; no
tree diff is built yet.

- **Atoms.** `Atoms::atoms(side, line, text, out)` is given the line's
  place, so a source that parsed the whole document answers from its tree.
  Each `Atom` has a `path` (node kinds from the root). Today the
  intra-line diff compares atoms by text. A structural pass will compare
  by path as well, so that a token that moved between nodes reads as
  moved.
- **Gaps.** `lines::gap` diffs the lines between two anchors with the
  histogram diff. A tree diff replaces it there: match the syntax nodes
  spanning the gap, then the leaves within matched nodes. The engine's
  incremental windows (cuts, anchors, gaps) stay as they are; only the gap
  matcher changes, and the oracle test still compares against the same
  matcher run from scratch.
- **Moves.** Grams are hashes of line ids. Node-level grams (a subtree's
  hash) would report moved functions even when their lines were
  re-indented.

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
