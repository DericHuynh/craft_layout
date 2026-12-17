# craft_syntax: an incremental, parallel parser native to craft_planes

*Design report, 2026-12-17. tree-sitter facts come from the tree-sitter source (`lib/src`, shallow clone of the default branch in `scratchpad/ext/tree-sitter`), read for design only. craft_planes line references are to `scratchpad/wt/reactive/planes`, and craft_ui's to `scratchpad/wt/ui`. Numbers marked "measured" come from `examples/bench.rs` and the tests on the 4-core build container, release profile.*

---

## 0. Summary and recommendation

**Keep tree-sitter's model. Rebuild its machinery on families.**

tree-sitter's model is the right one for an editor and a diff tool, and we keep it whole:

- grammars written as rules and compiled to LR tables;
- a concrete syntax tree with byte ranges;
- incremental reparsing that reuses untouched subtrees;
- error recovery that always yields a tree;
- a pattern language for queries and highlighting.

What we do not keep is how tree-sitter delivers results to a UI. It parses on one thread. Every consumer re-walks or re-queries the tree after every edit. Changes are reported as a list of byte ranges that the host has to map back onto its own state.

craft_planes already has better primitives for each of these:

| Need | craft_planes primitive |
|---|---|
| Per-node derived values | Keyed families |
| Answers that flip | Members |
| Changes by place | Splice logs |
| Positions | Prefix-sum trees |
| Parallel passes | A thread pool |

**The proposal is `craft_syntax`, a crate in four layers:**

1. **The engine** (`no_std` + `alloc`):
   - a grammar DSL in Rust;
   - a LALR(1) table generator, with GLR forks where precedence leaves a conflict;
   - a context-free lexer;
   - a parser with error recovery and subtree reuse;
   - trees in an arena whose node ids survive reparses.
2. **Parallelism** (`std`, on craft_planes' `Pool`):
   - chunked lexing with resynchronization;
   - a skeleton pass;
   - speculative parsing of regions, stitched by the same reuse that incremental parsing uses;
   - parallel query execution.
3. **Queries and highlighting:** tree-sitter's S-expression patterns, captures, quantifiers and predicates, and highlight queries.
4. **The reactive layer:**
   - query matches as a family keyed by node id;
   - "is this node changed" as a `Members` set;
   - the root's children as a splice log over a `Measured` order of byte sizes.

**The key invariant** makes everything else cheap: *a node id names an immutable subtree*. A reparse that reuses a subtree keeps its ids, and it makes new ids only where the text changed. Any family keyed by node id therefore runs exactly once per id. After an edit, it runs again only for the new nodes: the edited function's spine and its ancestors. The test `tests/reactive.rs::an_edit_in_one_function_matches_only_its_chunks_again` counts this.

**Correctness is checked by oracles, not by examples:**

- incremental reparse equals a fresh parse, over 150,000 random JSON edits and 90,000 random Rust edits;
- a parallel parse equals a sequential one;
- JSON acceptance equals serde_json's;
- the Rust grammar parses the repository's own sources.

---

## 1. What tree-sitter does, and where it is weak

### 1.1 Grammar → tables

- **Grammar DSL.** A `grammar.js` builds rule trees: `seq`, `choice`, `repeat`, `optional`, `field`, `alias`, `token`, and `prec`/`prec.left`/`prec.right`/`prec.dynamic`.
- **Preparation.** `prepare_grammar` does several things:
  - it expands choices into flat productions;
  - it turns `repeat` into hidden left-recursive helper rules (`_repeat1`);
  - it extracts tokens and builds a lexer;
  - it "inlines" rules marked inline;
  - it records field and alias maps per production (`production_id`).
- **Tables.** The generator builds LR(1) parse tables, merging states the way LALR does where that is safe. It resolves shift/reduce and reduce/reduce conflicts by precedence, then associativity. A conflict that is still left is an error unless the grammar lists it in `conflicts`. In that case the table keeps several actions and the runtime forks (GLR).
- **Lex modes.** Each parse state carries a lex mode: the set of tokens valid there. The lexer is context-aware, and keywords are extracted from a "word" token.

### 1.2 External scanners

Hand-written C functions lex what regular expressions cannot. Examples are Rust's raw strings and nested block comments, Python's indentation, and heredocs. A scanner has serialized state that is stored on the tree (`external_scanner_state`) so that reparses can resume it.

### 1.3 Trees

- `Subtree` is a reference-counted node (`subtree.h`). It holds its symbol, padding and size as `Length` (bytes plus a row/column extent), its child count, flags (`visible`, `named`, `extra`, `fragile_left/right`, `has_changes`, `is_missing`, `is_keyword`), `parse_state`, `lookahead_bytes`, `error_cost` and `dynamic_precedence`.
- Internal nodes keep their children inline. Hidden nodes exist in the tree, and the public `TSNode` API skips them.
- Positions are relative (padding + size), so a reused subtree needs no rewrite.

### 1.4 Incremental reparse

- **Marking edits.** `ts_tree_edit` walks the old tree and marks every node whose range, extended by its `lookahead_bytes`, touches the edit (`has_changes`). It also shifts positions.
- **Reusing nodes.** The parser keeps a `reusable_node` cursor that walks the old tree in step with the parse (`parser.c` `ts_parser__reuse_node`). At each position it tries the largest old node starting there. The node must:
  - have no changes and no errors;
  - not be fragile;
  - have the same external scanner state;
  - have a first leaf that could be lexed the same way in the current state (`ts_parser__can_reuse_first_leaf`: same lex mode, keyword rules).
  
  If so, it is pushed whole. Otherwise the parser descends to the node's children.
- **Rebalancing.** Repetition helpers are rebalanced into binary trees (`ts_subtree_balance`). This lets a long list be reused in large pieces.

### 1.5 Error recovery

When no version can proceed, `ts_parser__recover` considers:

- popping the stack back to an earlier state where the lookahead fits, with what it popped wrapped in an ERROR node;
- skipping the lookahead into an ERROR node;
- inserting a MISSING token where exactly one token would let the parse go on.

It compares costs (`error_costs.h`). Versions carry their error cost, and they are pruned and merged by cost and dynamic precedence.

### 1.6 Changed ranges

`ts_tree_get_changed_ranges` walks the old and new trees together (`get_changed_ranges.c`). It reports the byte ranges where the trees differ in structure. A host re-highlights those ranges.

### 1.7 Queries

- **Patterns** are S-expressions: `(kind field: (kind) @capture)`, `"literal"`, `_` (any node), `(_)` (any named node), `[alternatives]`, quantifiers `?` `*` `+`, anchors `.`, negated fields `!field`, and predicates `#eq?`, `#match?`, `#any-of?` (plus custom predicates the host evaluates).
- **Compilation.** Patterns compile to step lists. `ts_query_cursor` runs all patterns in one pass over a range, keeping partial matches as states. The result is captures in document order.

### 1.8 Highlight, injection and locals queries

`tree-sitter-highlight` runs `highlights.scm` and emits events in document order. In that pass:

- the first pattern that captures a node wins;
- `injections.scm` finds embedded languages (Markdown code blocks, JS in HTML) and parses them recursively;
- `locals.scm` tracks scopes, definitions and references, so a local variable is coloured as one.

### 1.9 Where it is weak

- **One thread.** Lexing, parsing and querying run on one core. tree-sitter's "parse in ranges" (`included_ranges`) is for injections, not for parallelism.
- **Whole-tree re-query.** After an edit, a host either re-runs highlights over the changed ranges plus a margin, or over the whole viewport. Neither knows which matches actually changed. Matches are not cached per node, because subtrees carry no identity a host can key on: `TSNode` is a (subtree, position) pair that is valid for one tree only.
- **No reactive invalidation.** `changed_ranges` is a list of byte ranges. It says nothing about which nodes, rows or matches are affected, so every consumer re-derives that itself.
- **Recovery is heuristic.** Incremental and fresh parses can differ after errors. tree-sitter accepts this, and it says so in its documentation of `fragile` nodes.

---

## 2. Mapping onto craft_planes

### 2.1 Nodes are keys with ids that outlive reparses

- **Storage.** A tree is an arena of fixed-size records (`src/tree.rs`, `Rec`, 44 bytes). Each record holds:
  - its kind and symbol;
  - the parse state it was made in;
  - its flags;
  - its padding, size and look-ahead reach;
  - a slice of an arena-wide children vector;
  - its parent;
  - its offset in the parent;
  - a generation.
- **Ids.** `NodeId` is `generation << 32 | slot`: stable while the node lives, and never reused for another node.
- **Immutability.** A node never changes after it is made, except for its parent and offset, which are rewritten when a reparse gives it a new parent. A reparse reuses whole subtrees with their ids, and single tokens too (`Reuse::leaf`: a leaf of the old tree at the same place, with the same kind, state, flags, padding, size and look-ahead, over unchanged bytes). New nodes are made only for the edited region and its ancestors.

So a family keyed by `NodeId` needs no dependencies at all. Its value is a pure function of the id's subtree, so it runs once per id, ever. "Re-run only for changed nodes" is then not a rule we enforce. It follows from the keys.

- **Garbage collection.** A fresh parse ends with `Arena::retain_reached` (frees what the root does not reach: discarded fork and recovery nodes) and `Arena::prelink` (sets every parent and offset). After a reparse, `settle` (`src/doc.rs`) walks the new nodes. It sets their children's parents and offsets, frees what the old tree no longer reaches, and reports the ids `added` and `removed`. Its cost is O(new nodes + the old spine), never O(tree).

### 2.2 The text is an order with splices

- **The root's children** (top-level items) are the tree's natural list of rows for a code view, an outline or a diff. A reparse reports them as a splice log (`Changes::top`: `Out(i)`, `In(i, id)`). This is the shape of craft_ui's `lists::Splice`, so `KeyedVirtualList` can replay it directly.
- **Positions** (designed, deferred: a consumer can build this from `Changes::top` today). Byte offsets of items would be a `Measured<NodeId>` (craft_planes' prefix-sum treap) with each item's byte size as its height:
  - `top_of(id)` gives an item's absolute start;
  - `meeting(lo, hi)` gives the items a byte range touches;
  - a splice costs O(log n).
  
  Families stay position-independent. A highlight span is stored relative to its node, and the absolute offset is added when it is read.
- **Changed ranges** come out of the reparse itself, with no tree diff: the merged byte ranges of new leaves (`Changes::ranges`). The splice log over items is the structural form, and `added`/`removed` is the per-node form.

### 2.3 Query matches as a derived family

- `reactive::Syntax` keeps a `Family<NodeId, Vec<Captured>>`: a chunk node's captures, relative to the chunk's start.
- **Chunks bound the family's size** (`highlight::Highlighter::chunks`). A node of at most `CHUNK_BYTES` (2 KB), or a leaf, is a *whole* chunk: all its matches, at any depth inside it. A larger node is a *container* chunk: only the matches of patterns that start at the node itself (a few patterns at one node), its children being chunks of their own. Whether a node is whole depends only on its own subtree, so the chunks of a reused subtree are the same ids as before. A 5 MB file has about 10,000 chunks instead of 1,500,000 nodes.
- **Spans.** `Syntax::spans()` is a `Derived<Rc<Vec<Span>>>` that reads the members of the current chunks and paints them (`highlight::paint`: one sort by start, longer first, then depth and pattern; inner captures paint over outer ones; the first pattern at a node wins).
- **Rereading.** After an edit only the new chunks run: the edited function's whole chunk and the containers above it. `tests/reactive.rs::an_edit_in_one_function_matches_only_its_chunks_again` checks that an edit inside one function of a large file matches at most 3 chunks, each covering the edit, and that the spans equal a fresh highlight.

### 2.4 Members for "changed" and for captures

- `Syntax::changed() -> Members<NodeId, Made>`. The source is the set of nodes the last reparse made (`Made`, a shared `Rc<BTreeSet<NodeId>>`: see §8, gap 6). A row asking `changed.is(cx, &id)` runs again only when its own answer flips: when its node becomes new, or stops being new on the next edit. This uses members' symmetric-difference walk (`members.rs`).
- `captured(name)` (deferred to phase 3) is a member set per capture name, for rows that render single tokens and ask "am I a keyword?". The set is a `MemberSet` that is not listed, so a change asks each row once and never builds a whole-file set.

### 2.5 Interfaces for consumers

- **craft_diff's `Tokens`/`Atoms` trait.** It needs leaves (`Tree::leaves`, each a `Node` with text, kind and byte range), node paths (`Node::path`: kinds from the root), and stable ids (`Node::id`). Atoms keyed by `NodeId` make a re-diff after an edit touch only new leaves.
- **craft_diff's structural diff** (`wt/diff/src/syntax/`). It walks down to a byte range with `Node::children_from(at)`, which binary-searches a node's children by their offsets rather than walking them from the first. It caches each changed region's diff by the ids of the region's largest nodes, which is exact because an id names an immutable subtree.
- **CodeEditor.** `highlight::Highlighter::spans(&tree, text)` returns `Vec<Span>` (a byte range and a capture index) with no overlaps, in order; `spans_parallel` does the same on a `Pool`. `Highlighter::classes` returns `Vec<(Range<usize>, Class)>`, the shape of `ui::highlight::tokens`: a capture name maps to `highlight::Class` (`Comment`, `String`, `Number`, `Keyword`, `Type`, `Function`) through `highlight::class_of`.
- **Markdown.** Code blocks are parsed per block (each its own `Document`), keyed by the block's node id in the Markdown tree. Injections (§6) do the same automatically.

---

## 3. Parallelism

All parallel work runs on craft_planes' `Pool` (`par.rs`):

- `Pool::map` for independent pieces (lex chunks, speculation runs, highlight chunks);
- `Pool::run` for writing disjoint slices of one arena (the join, §3.2).

The pool is the same one that `settle` uses, so a UI that settles on threads and a parse share threads, with no second runtime.

### 3.1 Lexing in chunks

The lexer is **context-free between tokens**: a token is a function of where lexing starts and of the bytes it examines. Rust's nested block comments, raw strings and lifetime-versus-character are each one token, scanned by hand-written scanners. Context-sensitive splits such as `>>` closing two generic lists are left to the parser (`Grammar::split`).

The parallel lexer works in three steps:

1. It cuts the text into `4 × threads` chunks.
2. It lexes each chunk at once, as if a token began at its first byte.
3. It stitches the chunks on one thread. Where the true stream reaches a position at which the next chunk also started a token, the two agree from then on (the same start, the same bytes). Before that point, the true stream is relexed. This is usually zero to two tokens; a chunk that starts inside a string or comment needs more.

`Lexer::lex_chunked` does this, and the unit test `parallel::chunked_lexing_gives_the_tokens_of_one_pass` checks it token for token.

**Expected speedup:** near-linear in threads. Lexing is about 15% of a full sequential parse (measured: 15–35 ms of 155–290 ms on 4 threads).

### 3.2 Skeleton, regions, speculation, stitching

- **Skeleton.** Each grammar names its brackets, a depth and the tokens after which a region may start. Each boundary gets a class: the opening token around it, or END at depth 0. For Rust that is `{ ( [` against `} ) ]`, depth 0, after `}` and `;`: top-level items. For JSON it is depth 1 after `,`: the elements of the top-level array or object. One pass over the token array finds the region starts. The boundaries are guesses, and a wrong one costs speed, not correctness.
- **Guessing the state.** A probe parses a prefix sequentially (up to the 64th boundary, or `len / (tasks + 1)` bytes) and records the parse state at each boundary, after reducing for the boundary's token. The guess for a class is the state seen most often there. For a repeat this is the state "after at least one item", which every later boundary shares; the first boundary's state ("no item yet") is the minority.
- **Speculation.** The boundaries are cut into groups, and each group is parsed on the pool. Each region starts from the guessed state over a stack whose bottom is unknown. It runs until a reduction would reach below that bottom: the region's item is complete, with the true next token as its lookahead. The nodes left on the stack are candidates, each with its parse state. A region that meets an error, or ends with several versions, is dropped. When an item ends at a place that is not a boundary (Rust attributes before an item), speculation continues from there to the next separator or boundary. Each thread's arena is trimmed to what its candidates reach (`retain_reached`) and pre-linked (`prelink`). Each group builds into an arena of its own, and the arenas are joined by copying disjoint slices in parallel, with indices shifted during the copy (`parallel::join`, which writes into the vectors' spare capacity under `unsafe`: see §8, gap 7).
- **Stitching.** One sequential parse runs over the token array, with the candidates as a reuse source. Wherever it reaches a candidate's start in the candidate's state, it pushes the candidate whole. This is exactly the reuse rule of incremental reparsing (§4), so the stitched tree is the sequential tree. `tests/parallel.rs` compares S-expressions.

**Expected speedup:** stitching costs O(items), so the parse proper divides by the thread count. The arena join is memory-bound. For a 5 MB Rust file on 4 threads, expect about 2.5–3.5× end to end. Measured: ×2.50–2.76 (§9). The speculation itself is the large part (106 ms of 155 ms on 4 threads); stitching and the join are about 20% of the time on 4 threads.

### 3.3 Parallel queries

- **Highlighting.** `highlight::Highlighter::spans_parallel` runs the chunks (§2.3) on the pool with `Pool::map`. Chunks are independent: each is a pure function of its subtree. A final pass resolves overlaps in document order.
- **Settling.** `reactive::Syntax` is built on a single-threaded `Cx` (it holds `Rc`s). A `Cx<Shared>` version would let the new chunks after an edit settle on the pool; after a keystroke there are at most a handful, so this is deferred.

**Expected speedup:** linear for a full-file highlight. Reparse highlights are too small to need it.

### 3.4 Incremental edits in parallel

Edits that touch separate regions (multi-cursor edits, a search-and-replace, a formatter's output) each relex locally, which is already independent work.

Each edited top-level item can be speculatively reparsed on the pool, from the state its old node recorded. The stitching reparse then reuses the results together with the untouched old nodes. One reuse source answers from both: the old tree's cursor and the speculation candidates.

This is designed but not yet built (phase 3). A keystroke reparses in 0.1 ms in a 28 KB file and 5 ms in a 5 MB one (§9). The 5 MB cost is O(top-level items): the root's repeat is a flat list that the reparse walks. Balanced repeats (phase 3) make it O(log n). The parallel gain only shows for many simultaneous edits.

---

## 4. Why incremental and parallel parses equal fresh ones

A node N is **reusable** at position p in parse state S when all of the following hold:

1. N was made from state S (`Rec::state`);
2. the bytes from N's padding start to the end of everything its parse looked at are unchanged (`Rec::la`, its look-ahead reach);
3. N contains no error or missing token;
4. N was made with one parse version throughout, and not on behalf of an error recovery (`F_FRAGILE`);
5. N does not end inside a token the parser split.

**Why this is exact.** LR parsing is deterministic in the top state and the token sequence. Above S, the parse never looks below S until it reduces past S. The tokens are identical, because a context-free lexer started at the same byte over the same bytes gives the same tokens, look-ahead included. So the parse from S over N's tokens makes N again, and the reductions that complete N happen with the same lookahead.

**Where it is not exact, and how we exclude it:**

- **Forks.** A forked version may reduce below S, or merge by a cost that depends on the stack below S. So anything made while more than one version is alive is fragile, and fragility propagates to every ancestor.
- **Recovery.** Whether a reduction happens at all can be a recovery's choice, and recovery looks at the whole stack. Two cases come from the oracle:
  - a node reduced for a MISSING token's sake;
  - a node reduced with a lookahead that follows tokens a recovery skipped.
  
  Both are fragile. In general, everything reduced between a recovery and the next real shift is fragile.

**What this rests on.** tree-sitter accepts small differences between incremental and fresh trees after errors. We do not: the oracle (`tests/incremental.rs`) compares S-expressions after every random edit, including edits that break the text badly. Parallel stitching rests on the same argument, since a speculative candidate is a node "from an old parse" over the same tokens.

**The lexer side.** Each token records `peek`: one past the last byte its lexer examined, with the end of the text counting as a byte. A scanner that fails still reports how far it looked. A node's `la` is the farthest `peek` of its tokens and of the lookahead token it was reduced with. An insertion exactly at `peek` leaves the token alone, while an insertion inside the range, or at the end of the text after a token that looked at the end, invalidates it.

---

## 5. Grammar authoring

**The DSL** (`src/grammar.rs`) is tree-sitter's vocabulary in Rust:

- `seq!`, `choice!`, `repeat`, `repeat1`, `opt`, `field`, `prec`, `prec_left`, `prec_right`, `prec_dynamic`, `alias`, `sep`, `sep1`;
- string literals are tokens, and `s("name")` refers to a rule or a named token;
- names starting with `_` are hidden.

Named tokens are Rust functions (`Scanner`) rather than regular expressions. A scanner returns where its token ends and how far it looked. Most grammars need ten or so scanners: identifiers, numbers, strings, comments. `src/scan.rs` holds tested ones for JSON and Rust.

**Why scanners instead of regexes.** A regex-to-DFA compiler is a project of its own. Hand-written scanners are also what tree-sitter needs for every hard case anyway (external scanners). And they report their look-ahead exactly, which incremental reuse depends on. We lose declarative token definitions and the automatic conflict detection between tokens.

**When tables are built.** The options:

| Option | Cost | Benefit |
|---|---|---|
| At startup (now) | The Rust grammar's LALR(1) tables (2,319 states, 1,288 productions) take 25 ms to build in a release build (measured). | No build step, and grammars are plain values: tests can build variants. |
| `build.rs` | Generate the tables as `static` arrays. | A few hundred KB of rodata; zero startup; tables reviewable as data. The same `table::build` runs in `build.rs`, and only serialization is new. |
| `const fn` generation | — | Not practical: table generation needs maps and growable vectors, which const evaluation does not offer at this size. |

**Recommendation:** startup building now, with the `OnceLock` cache in `langs::*::language()`. Move to `build.rs` serialization (phase 3) when a third grammar or a WASM target makes startup cost visible.

**Why LALR(1) plus GLR, not canonical LR(1).** LALR merges states that canonical LR(1) keeps apart: a few hundred states for JSON, a few thousand for Rust. Its extra reduce/reduce conflicts are rare in practice, and where they appear the parser forks and the GLR machinery resolves them. tree-sitter makes the same trade.

---

## 6. Phases

Each phase is shippable on its own and tested by oracles.

| Phase | Delivers | Tests |
|---|---|---|
| **1 (this change)** | Engine: DSL, LALR(1) + GLR tables, lexer, parser with recovery, incremental reparse, trees with stable ids. JSON and Rust grammars good enough for highlighting. Query engine, highlight queries for both. Parallel lex + speculative parse + parallel highlight. Reactive layer: highlight family, changed members, items splice log (`Changes::top`). Benchmarks. | Incremental = fresh (random edits); parallel = sequential; JSON = serde_json; Rust parses the repo's sources; query unit tests; rerun counting. |
| 2 | Wire into craft_ui: `CodeEditor`'s `highlight_with` from a `Document` kept per editor, updated from text edits; Markdown code blocks; the craft_diff `Tokens` adapter. | Highlight spans equal before/after edits; UI census shows rows rerun only for edited lines. |
| 3 | `build.rs` tables; balanced repeat chunks (reuse runs of items in O(log n)); parallel incremental reparse of separate edits; `captured(name)` member sets; locals queries. | Keystroke reparse independent of item count; same oracles. |
| 4 | Injections (Markdown fences, Rust doc comments, `format!` strings); more grammars (TOML, Markdown block structure, Python with an indent scanner); row/column points. | Injection oracle: parse of a block equals a standalone parse. |

---

## 7. Status and measurements

Phase 1 is built. See §9 for the numbers from the last run of `examples/bench.rs` and the tests.

**The Rust grammar** (`src/langs/rust.rs`) follows tree-sitter-rust's node names where it can, with these deviations:

- **No-struct expressions.** `if`, `while`, `match` and `for` heads cannot hold a struct literal. Thirteen expression rules have an `_ns` copy that excludes it, made with `Grammar::rule_as` so their nodes show the ordinary kind names.
- **`::<` is one token.** The turbofish is `turbofish_arguments`, shown as `type_arguments`. This removes the `<` comparison-versus-generics conflicts without GLR.
- **Primitive types are `type_identifier`.** The highlight query tells them apart with `#match?`.
- **Splits.** `>>`, `>>=`, `>=`, `<<`, `&&` and `||` are split by the parser where the whole token does not fit (`Grammar::split`).
- **Precedence.** Shift precedence comes from items in progress (dot past 0) whose next symbol is the token or has it in its FIRST set, as in tree-sitter. Seven conflict cells remain and fork at run time (`Grammar::conflict_report`, `SHOW_CONFLICTS=1 cargo test grammar_conflicts`).
- **Known limitation.** `pub (A, B)` as a tuple-struct field (a visibility followed by a parenthesised tuple type) parses `(` as part of `pub(...)`. `visibility_modifier` is `prec_right` so that `pub(crate)` never forks; rustc has the same ambiguity and resolves it the same way except for this form.
- **Not covered:** contextual keywords as identifiers (`union`, `default`, `auto`, `raw` used as names), and macro bodies other than token trees.

All 228 `.rs` files under `ui/src` and `reactive/planes/src` (4.5 MB) parse with no ERROR or MISSING nodes.

---

## 8. craft_planes gaps found

None of these was worked around by editing craft_planes.

1. **Families cannot drop members by key.** After a reparse, the ids of removed chunks stay as members of the highlight family, with their values, until the family is dropped. `reactive::Syntax` works around this by rebuilding its family when its keys exceed twice the live chunks plus 64. A `Cx::forget(family, key)` (or `retain`) would make this exact. Members already handle a key whose source set dropped it.
2. **`Order`, `Splice` and the splice `Log` live in craft_ui** (`ui/src/rx/lists.rs`), not in craft_planes. craft_syntax defines its own `Splice<K>` (`Changes::top`) with the same variants. Moving `Splice` and `Log` into craft_planes would let both crates share one type and let `KeyedVirtualList` replay a syntax tree's items directly.
3. **No scope/spawn for uneven work.** `Pool::map` and `Pool::run` hand out items by index. Joining per-thread arenas needs disjoint sub-slices of different lengths. We use `Pool::run` with the pieces behind a `Mutex` per part. A `Pool::scope`/`spawn` (rayon's scope) would be the natural API.
4. **`Pool::map` has no per-thread state.** Lexing chunks and matching highlight chunks allocate per item. A `map_with(init)` variant would save allocations.
5. **`Measured` keeps a `BTreeMap<K, u32>` per key.** That is fine for `NodeId` (u64), but every splice goes through a map insert or remove. A version that keeps the key inline (no map) for windowed use would halve the cost. (craft_syntax does not yet keep a `Measured`: `Changes::top` is the splice log a consumer would apply.)
6. **`MemberSet` is implemented only for `KeySet`, `BTreeSet` and `Option`.** A member source that is shared (`Rc<BTreeSet<_>>`, `Arc<_>`) needs a newtype (`reactive::Made`). Blanket impls for `Rc<S>` and `Arc<S>` where `S: MemberSet` would remove it.
7. **No safe parallel write into disjoint ranges of one `Vec`.** The arena join reserves the total length, has each task write its range of the spare capacity through a raw pointer, then calls `set_len` (one `unsafe` block, with a SAFETY comment, in `parallel::join`). A `Pool::fill(&mut Vec<T>, lengths, f)` that hands each task its `&mut [MaybeUninit<T>]` would make this safe.

---

## 9. Measurements and tests (last run)

**Machine:** the shared 4-core build container. Other agents' builds ran at the same time (load 3–14). `examples/bench.rs` first runs a machine check (4 independent parses on 1 thread, then on 4 threads) and prints how much parallelism is actually available. Parallel ratios below are from a run where the check showed ×3+ available. Under full load the check shows ×0.97 and the parallel ratios collapse to ×1.3–1.4.

Release profile, `cargo run --release --example bench --features ts-compare`, Rust corpus filled to 5,004,483 bytes (1,080,883 tokens, 1,571,315 nodes):

| Measure | Result |
|---|---|
| Rust table build | 25 ms (2,319 states, 7 conflict cells) |
| Parse, 1 thread | 385–388 ms (13 MB/s) |
| Parse, 2 threads | 220 ms (×1.76) |
| Parse, 4 threads | 155 ms (×2.50); best run 157 ms at ×2.76 against a slower 1-thread run |
| 4-thread phases | lex 15 ms, probe 7 ms, speculate 106 ms, join 13 ms, stitch 17 ms, settle 2.5 ms; 7,710 of 7,710 speculated items reused |
| Highlight, whole file | 234 ms on 1 thread (768,061 spans); 213 ms on 4 threads under load |
| Keystroke reparse, 5 MB | median 5.2 ms |
| Keystroke reparse, 28 KB (`ui/src/rx/mod.rs`) | median 0.1 ms |
| tree-sitter 0.25 + tree-sitter-rust 0.24, parse 1 thread | 721–848 ms (5.9–6.9 MB/s) |
| tree-sitter keystroke reparse, 5 MB | median 9.9–14.0 ms |

So on one thread we parse about 1.9× faster than tree-sitter, and on four about 4.5–5× faster. Keystroke reparses are about 2× faster. tree-sitter's `edit` plus a reparse with the old tree is measured on the same edit.

**Tests** (`cargo test`, all passing):

| File | Tests |
|---|---|
| `src/` unit tests | 3: scanners, query regexes, chunked lexing equals one pass |
| `tests/incremental.rs` | JSON and Rust: incremental reparse equals a fresh parse after every random edit (default 30 seeds; `SEEDS=1500` passes: 150,000 JSON and 90,000 Rust reparses) |
| `tests/json.rs` | 2: acceptance equals serde_json over random generated and mutated documents; tree shape |
| `tests/parallel.rs` | parallel equals sequential: Rust corpus on 2 and 4 threads, large JSON arrays and objects, texts with errors, small texts |
| `tests/query.rs` | 8: patterns, wildcards and quantifiers, predicates, Rust patterns, query errors, JSON and Rust classes, corpus spans disjoint and parallel equals sequential |
| `tests/reactive.rs` | 3: an edit in one function matches only its chunks again; spans after random edits equal a fresh highlight; changed nodes as members |
| `tests/rust_corpus.rs` | conflicts are few; all 228 corpus files parse with no ERROR nodes |

**Deferred:** balanced repeats (O(log n) keystrokes in huge files), `build.rs` tables, parallel incremental reparse, `captured(name)` member sets, query anchors (`.`), top-level sibling sequences and groups of more than one pattern, injections and locals, a `Measured` order of items in the reactive layer, `Cx<Shared>` settling, more grammars.
