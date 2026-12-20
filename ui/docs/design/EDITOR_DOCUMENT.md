# Editor document and syntax plan

The code editor shares immutable rope roots with undo, viewport layout,
and syntax. The existing `String` binding still exposes edits immediately.
A document root supplies line and UTF-16 offsets. Layout shapes the
requested row ranges, and syntax keeps a contiguous parsed prefix.
Jumping into a new region can still synchronously parse the preceding
source.

## 1. Carry the edit through the field

Define an internal transaction with a base revision, non-overlapping
byte-range replacements, and the selection after the edit. Route typing,
paste, cut, deletion, and committed IME edits through the existing field
write path. Treat preedit as a transient overlay and apply one transaction
when it commits. Feed exact ranges to the line index and the syntax
session. External writes to the bound `String` still use a UTF-8-safe
diff. Preserve app rejection, undo grouping, and selection restoration.

Start on the current storage so the transaction behavior can be compared
directly with today's field. Use the existing editor and platform text
input tests as acceptance tests. Add randomized comparisons against a
`String` for batched replacements and undo, including edits at chunk
boundaries, CRLF, emoji, and mixed-direction text. See [the field's write
path](../../src/rx/text_input.rs) and [the syntax edit journal](../../../syntax/src/doc.rs).

Each committed replacement goes through the field's write path. A new
root records the range and its predecessor. The highlighter applies that
range directly when it observed the predecessor and has parsed its edited
region. It compares the parsed prefix when an external write or skipped
revision has no matching edit. Preedit is a temporary root, independent
of the committed value and undo history.

In the paired editor replay, this first step took 21.938 ms warm at the
median versus 21.810 ms on the merged `main` build and 49.676 ms for GPUI.
Cold medians were 31.588 ms and 32.965 ms for the two Craft builds. The
replay used the fixed `046ed83` fixtures, 80 warm samples, and eight
fresh processes per build. The first step establishes the edit handoff.
The storage prototype still has the full document copies to address.

## 2. Persist document roots

Compare a persistent rope with a balanced piece tree over immutable
original and inserted buffers. A rope supports bounded leaf sizes and
shared undo snapshots. A piece tree can retain the original file bytes
with fewer copies at open and needs a policy for merging fragments and
reclaiming old added bytes. Select the implementation after measuring
file load, edits, snapshot retention, and memory on native and WASM.

Store byte, line-break, and UTF-16 counts in the tree. Use them to locate
rows, source slices, and platform offsets without a separate array of
absolute byte positions. Resolve grapheme and bidi behavior from the
relevant text ranges. Retain immutable roots for undo and in-flight
readers. The target for a small internal edit is logarithmic tree work
plus the inserted bytes and touched leaves. Measure reclaiming large
deleted ranges and evicted undo separately. Whole-buffer reads through
the existing `String` binding, clipboard, and platform APIs can still
cost the size of the document.

The [storage replay](../../../tools/editor-benchmark/storage/README.md)
implements both trees with the same balancing and indexing logic. On the
5.98 MB fixture the piece tree had the lowest edit median and a similar
open time to the flat baseline. The rope read the viewport slightly
faster. The [IDE storage replay](../../../tools/editor-benchmark/storage/ide/README.md)
also measures incremental syntax and rust-analyzer diagnostics after edits
and undo. The rope had lower highlight tails in three of four pairs on
the larger IDE fixture and comparable editor peak RSS, so it is the
backend used by `CodeEditor`.

Undo and redo restore retained roots and publish their text through the
bound `String`. Normal edits mutate the bound string in place. The
renderer uses indexed rows and computes gutter numbers for those rows.
Accessibility can still read all the source bytes. The view keeps any
cached contiguous copy so undo roots retain only the tree. The parser reads a
bounded prefix from the tree and expands it when a token needs more
lookahead. Measure the cost to reclaim backing allocations after repeated
large deletions with a full undo history.

## 3. Resume syntax within a frame budget

Start by letting the syntax engine read from snapshot ranges. Its
token-source abstraction still supplies a contiguous byte slice for
lexical lookahead and parser decisions. Give scanners a cursor that can
cross leaves and track the farthest byte inspected. Materialize a bounded
slice only where a consumer needs contiguous bytes.

Retain parser checkpoints at validated boundaries. A checkpoint needs
the lexical boundary, lookahead extent, and enough parse state to resume,
including any live GLR branches. Reuse an existing suffix when its token
sequence and entering parser state agree. An edit to a multiline token
can invalidate checkpoints beyond its position. A cold jump can still
need earlier context when no valid checkpoint exists.

Prioritize the visible band and give indexing a byte or time budget.
Keep layout and hit testing available while exact colors catch up. Native
jobs can consume immutable revisions on a worker. WASM can yield between
steps through the host's frame scheduler. Publish results only for the
revision that requested them. Compare completed results with fresh
parses, including malformed input and edits while earlier jobs are
pending. Craft's existing speculative stitching already validates
candidate nodes against parser state. Rune's highlight session is a
reference for edit batches and budgeted viewport work. See [the token
source](../../../syntax/src/parser.rs) and [the stitching design](../../../syntax/DESIGN.md#32-skeleton-regions-speculation-stitching).

## Measurement gates

- Keep the current project replay and its correctness checks as a
  regression gate. Track p50 and p95 for warm replay and fresh-process
  startup, with the same GPUI and Rune adapters.
- Add a separate scaling replay on pinned real source fixtures at several
  sizes. Measure deep jumps before and after indexing, edits near both
  ends of the file, paste and undo, time to first paint, and time to
  exact syntax colors. Record bytes copied, bytes lexed, shaped rows,
  peak memory, and UI-thread time.
- Split cold startup into project enumeration, grammar and query load,
  initial syntax, first layout, and first paint. Use those measurements
  to decide where to optimize cold startup. Track process and grammar
  initialization separately from the edit path.
- Track the four remaining warm 2× targets independently. On the current
  fixture they are 0.266 ms for startup, 0.750 ms for opening the first
  project, 0.364 ms for switching projects, and 0.424 ms for committing a
  character. Measure scene initialization on startup and explorer row
  layout and paint on project changes. Measure syntax updates, row layout,
  and paint on character commits so storage savings can be distinguished
  from those costs.
- Require full-repaint equivalence and preserve UTF-16 selection, IME,
  undo, clipboard, and accessibility behavior on the existing public
  API. Verify scaling on native and WASM before replacing the current
  document path.
