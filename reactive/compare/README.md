# craft_reactive against reactive_graph, reactive_stores and dioxus-stores

Each operation written with each library's own pieces (`src/lib.rs` has
the table), timed with criterion:

```sh
cargo run --release --example counts   # what each operation recomputes, per library
cargo bench --bench ops                # the operations' times
cargo bench --bench scale              # graph shapes and sizes, with a plain-Rust baseline
cargo run --release --example memory   # bytes and allocations (a counting allocator)
cargo run --release --example threads  # throughput over threads
```

Versions: reactive_graph 0.2.16 (feature `effects`), reactive_stores 0.4.4,
dioxus-signals and dioxus-stores 0.7.10. Run 2026-12-04 on an AMD Ryzen 7
5800H, rustc 1.100.0-nightly 2026-08-28, release with thin LTO, one codegen
unit. The figures are criterion's medians.

| operation | craft_reactive | reactive_graph | reactive_stores | dioxus-stores |
|---|---|---|---|---|
| 1 untracked read | 4.7 ns | 26.4 ns | 25.9 ns | 9.6 ns |
| 2 tracked read (write, re-read a memo that reads it once) | 35.7 ns | 338 ns | 788 ns | 552 ns |
| 3 repeated tracked read (the memo reads it 100 times) | 579 ns | 7.33 µs | 26.5 µs | 19.3 µs |
| 4 field mutation (readers of a and b) | 41.5 ns | 647 ns ¹ | 835 ns | 588 ns |
| 5 aggregate mutation (readers of a, b, the whole) | 105 ns | 902 ns | 1.49 µs | 1.41 µs |
| 6 mutation with no value change (a reader and one after it) | 51.6 ns, 14.4 ns with `cx.set` | 504 ns | 942 ns | 558 ns |
| 7 one write, 100 dependents read | 3.36 µs | 42.2 µs | 69.8 µs | 38.0 µs |
| 8 dynamic dependency change | 46.1 ns | 424 ns | 726 ns | 616 ns |
| 9 transaction commit (10 writes, one eager observer) | 132 ns | 1.11 µs | 3.08 µs | — ² |

¹ reactive_graph has no field-level state: its column writes a whole
`RwSignal<Model>`, so both field readers run (`counts` shows it).
² Dioxus has no transaction and no synchronous effect: effects wait for
the VirtualDom's scheduler.

What each library recomputes (`counts`), which is the same work in every
column except where noted:

| operation | craft_reactive | reactive_graph | reactive_stores | dioxus-stores |
|---|---|---|---|---|
| field mutation: runs of reader a, reader b, whole reader | 1 0 1 | 1 1 1 | 1 0 1 | 1 0 1 |
| aggregate mutation: the same | 1 1 1 | 1 1 1 | 1 1 1 | 1 1 1 |
| no value change: the reader, the one after it | 1 0 (0 0 with `cx.set`) | 1 0 | 1 0 | 1 0 |
| transaction: observer runs per commit (unbatched) | 1 | 1 (10) | 1 (10) | — |

## Reading the numbers

- A write that leaves the value as it was still re-runs the readers of
  that cell in every library here: a plain write marks it changed.
  Each reader's output is compared, so nothing after it runs.
  `cx.set` compares before writing, and then nothing runs.
- Repeated reads of one cell in one rule cost craft_reactive about 5 ns
  each after the first (row 3 against row 2), the others 70 to 260 ns.
- The others are built for sharing across threads (reactive_graph's
  `Arc` and locks) or keep values in generational boxes (Dioxus), and
  they pay for it on every access. craft_reactive is single-threaded,
  and its handles are borrows checked at compile time.
- Dioxus memos also send a wake-up per write to the VirtualDom's
  scheduler. Its queue is drained every 1,024 iterations outside the timed
  part, so its column is the synchronous path only.

## Memory and allocations (`examples/memory.rs`)

Bytes the heap holds afterwards, spare capacity of growing arenas
included; allocations are allocator calls. craft_reactive's own sizes:
a graph node is 104 B, an edge 20 B, a handle 8 B.

| measure | craft_reactive | reactive_graph | reactive_stores | dioxus-stores | plain Rust |
|---|---|---|---|---|---|
| per signal (`u64`) | 173 B, 1 alloc | 302 B, 5 allocs | 302 B, 5 allocs | 205 B, 4 allocs | 8 B, 0 |
| per derived value (one dependency, read once) | 288 B, 3 allocs | 821 B, 10 allocs | 821 B, 10 allocs | 1,097 B, 19 allocs | — |
| per dependency edge | 24 B, 1 alloc ¹ | 68 B, 0.02 allocs | — ² | 127 B, 1 alloc | — |
| 1,000,000 cells with a reader each | 413 MB, 5.0 M allocs | 1,130 MB, 15 M allocs | 1,130 MB, 15 M allocs | 1,451 MB, 24 M allocs | 16 MB, 1 alloc |
| allocations per op, steady state: field write+read / dependency switch / transaction | 0 / 0 / 0 | 15 / 8 / 12 | 34 / 12 / 24 | 7 / 4 / — | 0 / 0 / 0 |

¹ The allocation is the source's subscriber list, made by its first
reader: a second and third reader of the same 1,000 cells cost 16 B per
edge and 11 allocations each in all.
² A store's fields are one node per path: reading two fields 1,000 times
is two subscriptions, so it has no per-read edge to measure.

## Graph shapes and sizes (`benches/scale.rs`)

Plain Rust does by hand what the graph recomputes (a value and its
doubled reader in a `Vec`, a loop down the chain). Medians, as above.

| scenario | craft_reactive | reactive_graph | reactive_stores | dioxus-stores | plain Rust |
|---|---|---|---|---|---|
| a make and drop 100,000 cells, each with a read reader | 16.6 ms | 57.2 ms | — | 327 ms | 35.6 µs |
| b random write+read across 100,000 cells and readers | 371 ns | 1.30 µs | — | 6.28 µs | 2.4 ns |
| c make and end a scope with a cell and a read reader | 171 ns | 555 ns | — | — ³ | — |
| d chain of 1,000 readers: write the head, read the tail | 59.9 µs | 542 µs | — | stale ⁴ | 122 ns |
| e diamond: 1 source, 100 middles, a sink summing them | 6.36 µs | 53.3 µs | — | stale ⁴ | 19.5 ns |
| f a reader of the first n of 100 cells, n between 10 and 90 | 482 ns | 6.00 µs | — | 7.18 µs | 4.5 ns |
| g nested model 4 deep: write the deepest field, read it, a sibling, the whole | 75.7 ns | — | 2.65 µs | 1.52 µs | 1.6 ns |

³ Dioxus has no scope apart from components.
⁴ A Dioxus memo that reads other memos reads stale until the
VirtualDom's scheduler runs: after a write the diamond's sink still says
4,950, not 5,050, and has not run (`counts`). Timing it would time less
work and an old answer.

craft_reactive and reactive_graph run the diamond's sink once per
write, with no glitch; every library with field-level state leaves the
nested model's sibling reader alone (`counts`).
Random access (b) costs craft_reactive nine times its single-cell write
(row 4 above): over 100,000 cells the graph no longer fits in cache.

## Threads (`examples/threads.rs`)

Million write+read operations per second, over all threads, on 16
hardware threads.

| threads | craft_reactive (a graph each) | reactive_graph (signals each) | reactive_graph (one shared signal, writes only) |
|---|---|---|---|
| 1 | 28.5 | 2.4 | 13.2 |
| 2 | 55.7 | 3.0 | 6.6 |
| 4 | 109 | 3.4 | 5.3 |
| 8 | 216 | 3.4 | 3.9 |

craft_reactive's graph is single-threaded (`Cx` is not `Send`): a thread
runs a graph of its own, and the graphs share nothing, so throughput
grows with threads. reactive_graph's signals are `Send + Sync`, but its
throughput barely grows even when each thread has signals of its own,
and falls when they share one. Writing and reading one signal from two
threads panics: a read tries the signal's lock without waiting and
reports a held lock as "a reactive value that has already been
disposed". Dioxus's memos keep unsynchronized storage, so it is left out.

## After the memory and bookkeeping work (DESIGN_LOG 45, 46)

craft_reactive alone, rerun on a quiet machine; the other columns are as
above.

| measure | before | after |
|---|---|---|
| per signal (`u64`) | 173 B, 1 alloc | 63 B, 0 allocs |
| per derived value | 288 B, 3 allocs | 140 B, 0 allocs |
| 1,000,000 cells with a reader each | 413 MB, 5.0 M allocs | 177 MB, under 700 allocs |
| a collection entry's model cells, once asked for | 242 B, 2.2 allocs | 75 B, 0.2 allocs |
| tracked read | 35.7 ns | 32.3 ns |
| field mutation | 41.5 ns | 38.5 ns |
| one write, 100 dependents | 3.36 µs | 2.83 µs |
| random write+read across 100,000 | 371 ns | 165 ns (66x plain Rust) |
| chain of 1,000 | 59.9 µs | 34.0 µs (277x) |
| diamond, 100 wide | 6.36 µs | 3.24 µs (159x) |
| make and drop 100,000 cells with readers | 16.6 ms | 10.6 ms |
