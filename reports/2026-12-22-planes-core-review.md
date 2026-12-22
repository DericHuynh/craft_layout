# craft_planes reviewed by building on it

2026-12-22, at `6db3ce0`. Two command-line programs were written on
`craft_planes` alone, using only its public API: a spreadsheet and a log
monitor ([`reactive/apps`](../reactive/apps/README.md)), about 2,600 lines
with their unit tests. Timings: 4-core Xeon at 2.30 GHz, Rust 1.100.1, release
builds. The engine was not changed.

## Rating: 7.5 / 10

| | Score | Why |
|---|---:|---|
| Correct values | 9 | No wrong value or missed or doubled alert traced to the engine. Float `sum()` is the exception (finding 3). |
| Speed | 9 | Work follows the change. The README's comparison with Dioxus reproduces. |
| Collections and async API | 8 | Most of both programs is domain code. Gaps in grouping and in chains over maps. |
| Diagnostics | 6 | `explain` is good, but cannot be asked about a family member or a collection entry. |
| Documentation | 6 | Exact and complete, but written as a design record. There is no tutorial. |
| Memory over time | 4 | Two ways to leak in ordinary long-running use (findings 1 and 2). |

The overall score is a judgement, not an average. The core idea works and is
well tested; findings 1 and 2 are what stand between it and a program that
stays up. With those fixed I would give it 8.5.

## Findings

`cd reactive/apps/findings && cargo run --release` reproduces all five.

### 1. A disposed scope never gives back a collection or family (major)

| 20,000 scopes made and disposed | Bytes held | ns each, first 1,000 | ns each, last 10,000 |
|---|---:|---:|---:|
| an input, a derive, an effect | 6 KB | 168 | 130 |
| a `keyed` with one entry | 20.5 MB | 796 | 7,701 |
| a `family` with one member | 26.8 MB | 671 | 9,774 |

At 100,000 scopes with a `keyed`, the average reached 226 µs each and 92 MB
was held. `fresh` contexts behave the same with about half the memory.

Two causes:

- `new_fam` (`lib.rs:1573`) always appends a family. `bury` empties a dead one
  but its index is never used again.
- `retire_family` (`scope.rs:640`) walks every family ever made to take its
  sinks off their `notify` lists, so disposal is linear in that number.

Any component that owns a collection and comes and goes will hit this: a tab,
a dialog, a connection, or a service in `pulse`, where each one forgotten leaves
about 16 KB.

**Fix:** record which collection each sink is on, so that only that list is
visited. Then reuse the index of a buried family. A persistent handle would
need a generation check, or the index could be reused only in `fresh`
contexts, where handles cannot outlive their scope.

### 2. A removed key's slot is never reused (major)

With 1,000 live entries and keys never used twice, 1,000,000 inserts leave
38.7 MB, about 39 bytes a key, and `iter` over those 1,000 entries takes
690 µs instead of 9 µs. `len` slows down too. Queues, logs, sessions and
sliding windows all look like this.

The comment on `GHOST` (`lib.rs:222`) gives the reason: a sink may still owe
the slot a difference. The README does not mention the cost.

`pulse` keeps its own list of free keys and uses those as keys, which holds
its heap flat over 980,000 requests. Every user with such data has to discover
this.

**Fix:** free the slot once each sink on the collection has applied its
differences. Until then, document it on `keyed` and `remove`.

### 3. `sum()` accepts floats and can be wrong for good (major)

`sum()` takes values off by subtracting. After `1e17` is added and removed,
0.1 sums to 0. After a NaN is added and removed, the sum stays NaN. The
`reducers` module knows this and refuses `sum::<f64>()` at compile time, but
`Chain::sum` and `MapChain::sum` accept it.

**Fix:** require the same `Retract` guarantee, or use the segment tree of
`fold` for floats, which adds afresh. `fold(cx, 0.0, |a, b| a + b)` is the
safe spelling today.

### 4. The first read of a deep family overflows the stack (moderate)

Checks walk an explicit stack, as the README says, but a first run recurses
through the user's rule: 10,000 members deep works and 20,000 kills the
process on an 8 MB stack. Once each member exists, a chain of 1,000,000
updates without trouble.

`sheet` sorts new formulas sources first and reads them in that order. That
needed a second dependency graph beside the engine's.

**Fix:** document the limit on `recursive_family` with that remedy.

### 5. Cycles can only panic, and the panic names no cell (moderate)

The message is `cycle: a rule reads its own value`. It gives no key and no
path. Entry 47 of the design log describes naming the loop, and the test it
cites, `probe_cycles.rs`, is not in this crate, so this looks lost in the
move from the earlier engine.

The graph is sound after the panic, which is good: other cells read, and the
cycle heals when a link is cut. But a rule cannot ask whether a read would
close a cycle, so `sheet` finds cycles in the formulas itself, 100 lines.
A formula like `INDIRECT`, whose reads are known only as it runs, cannot be
offered safely.

**Fix:** name the loop again. A `try_at` returning an error on a cycle would
remove the need for the second graph.

### Smaller things

- **No `group_by`.** Statistics per service or route need a collection each,
  filled by hand. That is most of the bookkeeping in `pulse`.
- **Chains over a map lack ordering.** `cx.map(..).incremental()` has no
  `filter`, `sort_by_key`, `take` or `collect`, though a collection's does.
- **`explain` stops at cells.** Family members and entries are not
  `DiagnosticTarget`s or `Handle`s, so `sheet` cannot use `explain` or
  `is_observed` for a cell and builds its `why` command from formula text.
- **Root scope.** Work started in a service's effect belongs to that service.
  A `fresh` context has `at_root`; a persistent one does not, so `pulse` makes
  an empty scope and enters it.
- **A missing `PartialEq`** on a derived type is reported as `P: Value<_>` is
  not satisfied. A `diagnostic::on_unimplemented` note would help.

## What worked well

- **Values are trustworthy.** `sheet` matched a from-scratch evaluator over
  4,000 random programs of 40 steps, with cycles, undo, watchers and parallel
  settling. `pulse` matched a recount of its window over 3,000 programs of 120
  steps. The one mismatch along the way was a bug in `sheet`. The engine's own
  model and differential tests passed 20,000 seeds with the oracle on, and its
  `std` test suite passes.
- **Edits cost what they reach.**

  | sheet | formulas | edit, one input | evaluated | every formula |
  |---|---:|---:|---:|---:|
  | 10,000 invoice rows | 31,001 | 0.12 ms | 5 | 5.3 ms |
  | 100,000 invoice rows | 310,001 | 2.6 ms | 5 | 155 ms |
  | a chain | 99,999 | 20 ms | 99,999 | 10 ms |

  Most of the 2.6 ms is one total reading 10,000 cells. The chain is the worst
  case: when everything changes, tracking costs about twice a plain loop.
- **Against Dioxus signals** its own benchmark gives 9 to 214 times faster
  here, in line with the README's 10 to 164.
- **Few concepts.** Reads track themselves, a read after a write is fresh, and
  the borrow checker rejects writing in a rule. `transaction`, `members_of`,
  `derive_in_place` and custom reducers each fitted a real need directly.
- **Async and threads.** Retries with backoff are an ordinary `async fn` given
  to `cx.task`. `Writer`, `on_sent` and `on_wake` fit a plain condition
  variable, with no runtime. `pulse` replays 1.2 million log lines in 0.8 s.

`settle` on 4 threads is worth it for expensive rules: 3.3 times faster at
3 µs a rule. For the small keyed formulas of `sheet` it gave 1.3 times.

## Limits of this review

It did not cover models, `bindings`, optimistic actions, transitions, hot
reload or wasm. The Verus proofs were not run. Both programs are new, so
nothing here speaks to upgrades or long use in production.
