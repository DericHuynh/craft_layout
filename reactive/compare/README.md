# craft_reactive against reactive_graph, reactive_stores and dioxus-stores

Each operation written with each library's own pieces (`src/lib.rs` has
the table), timed with criterion:

```sh
cargo run --release --example counts   # what each operation recomputes, per library
cargo bench --bench ops                # the times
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
