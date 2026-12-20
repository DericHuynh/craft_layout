# Persistent editor storage replay

The rope and piece tree share an AVL index and retain old roots for undo.
Each node summarizes bytes, line breaks, and UTF-16 units. The rope owns
bounded chunks and coalesces adjacent small leaves. The piece tree holds
byte ranges into shared allocations and can split a leaf without copying
its text. Both use a 4 KiB maximum leaf size so line and UTF-16 lookup
scan at most one leaf after descending the index.

The replay compares those prototypes with a flat snapshot that copies
its text on edit and shifts an incremental line-start table. It opens
each source, makes 192 edits near the top, middle, and end, reads a
40-line viewport and its UTF-16 start after each edit, and periodically
undoes an edit. It retains up to 48 old snapshots and compares the final
bytes with independently edited `String` bytes. Materializing a full
`String` is timed separately. The editor's existing `String` binding
would pay this cost at the boundary when it requests the full document.

## Reproduce

```sh
rustc +1.100.1 --edition=2024 --test tools/editor-benchmark/storage/replay.rs -o /path/to/storage-tests
/path/to/storage-tests
rustc +1.100.1 --edition=2024 -O tools/editor-benchmark/storage/replay.rs -o /path/to/storage-replay
taskset -c 4 /path/to/storage-replay /path/to/gpui-pre-0.3.12/src/window.rs /path/to/ui-sources.rs /path/to/framework-sources.rs
```

The first input is a single source file from the same GPUI version as the
project replay. The two corpora concatenate the pinned Craft fixture's
real Rust sources, with path comments between files. From the `046ed83`
fixture checkout, build them with the following script.

```python
from pathlib import Path

fixtures = {
    "ui-sources.rs": ["ui/src"],
    "framework-sources.rs": ["ui/src", "reactive/planes/src", "syntax/src"],
}
for name, dirs in fixtures.items():
    with Path(name).open("w", encoding="utf-8") as out:
        for directory in dirs:
            for path in sorted(Path(directory).rglob("*.rs")):
                out.write(f"\n// {path}\n")
                out.write(path.read_text(encoding="utf-8"))
```

## Results

Nine rotated runs per backend on one logical AMD EPYC 9V74 CPU. Open
starts with the same owned `String` in all three cases. Times are p50.
Retained memory estimates unique tree nodes and backing buffers held by
the final snapshot and undo history. The estimates exclude allocator
overhead and transient allocations.

| Input | Buffer | Open, ms | Edit, µs | Viewport, µs | Full string, ms | Retained, MiB |
|---|---|---:|---:|---:|---:|---:|
| 416 KB GPUI source | Flat | 0.307 | 45.86 | 57.16 | 0.021 | 23.49 |
| | Rope | 0.309 | 1.47 | 1.15 | 0.019 | 0.50 |
| | Piece tree | 0.312 | 0.58 | 1.35 | 0.123 | 0.48 |
| 4.92 MB Craft UI corpus | Flat | 2.727 | 580.82 | 644.08 | 0.420 | 269.38 |
| | Rope | 3.139 | 1.49 | 0.61 | 1.609 | 4.96 |
| | Piece tree | 2.752 | 0.75 | 0.77 | 0.266 | 4.95 |
| 5.98 MB Craft framework corpus | Flat | 3.399 | 711.18 | 820.45 | 0.550 | 327.53 |
| | Rope | 3.779 | 1.61 | 1.93 | 0.267 | 6.01 |
| | Piece tree | 3.380 | 0.79 | 2.18 | 1.809 | 6.00 |

The piece tree is the stronger first integration candidate for edits and
open time. The rope had the fastest viewport lookup across these inputs,
with a small absolute difference. Materialization was sensitive to input
and allocation costs. The piece tree's 5.98 MB result reinforces the need
to keep viewport reads and syntax queries on ranges. These tools measure
storage operations. The [project editor replay](../README.md) measures
the existing Craft, GPUI, and Rune applications separately.

The [incremental syntax and LSP replay](ide/README.md) compares these same
backends with Craft's Rust parser and a separate rust-analyzer process.
