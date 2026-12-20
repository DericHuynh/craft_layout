# Editor storage with incremental syntax and LSP

The replay runs the same two document backends used by the
[storage replay](../README.md). The editor process uses Craft's retained
Rust syntax tree. A second process runs rust-analyzer over LSP. Both
processes receive the same replacements, with byte offsets for Craft
syntax and UTF-16 positions for LSP.

The driver builds two dependency-free Cargo fixtures by repeating modules
from Craft's easing implementation and adding a small diagnostic probe
to each module. The resulting Rust files are 546,048 and 2,047,680 bytes.
One warmup edit loads project analysis. Each measured session then
makes 80 replacements at distant positions, including multiline Unicode
pastes, and undoes the latest 48. Undo restores a retained document root
and sends the corresponding inverse replacement to syntax and LSP.

Highlight latency covers applying the edit, preparing its incremental
LSP change, reparsing, and matching captures for a 41-row band. It includes
reading the visible source ranges and excludes drawing. Diagnostic latency
starts before the editor receives the edit and ends at the response to
`textDocument/diagnostic` after `didChange`. This uses rust-analyzer's
interactive diagnostics with check-on-save disabled. The harness validates
the expected missing-macro diagnostics on every version and includes
server-request retries in elapsed time. It also checks UTF-16 change
ranges, matching highlight signatures across both backends, and exact final
source bytes.

Peak RSS is measured on Linux through the last undo. The editor column
includes its parser, caches, and history. The rust-analyzer column is
the server's separate peak. The fixture generator and validation
controller run in a third process.

## Reproduce

```sh
rustup component add rust-analyzer rust-src --toolchain 1.100.1
cargo +1.100.1 build --release --locked \
    --manifest-path tools/editor-benchmark/storage/ide/Cargo.toml \
    --target-dir /path/to/build
for size in small large; do
    rounds=3
    if [ "$size" = large ]; then rounds=4; fi
    RUSTUP_TOOLCHAIN=1.100.1 CRAFT_THREADS=1 \
        python3 tools/editor-benchmark/storage/ide/replay.py \
        --editor /path/to/build/release/editor-storage-ide-replay \
        --server "$(rustup which --toolchain 1.100.1 rust-analyzer)" \
        --output /path/to/results --size "$size" --rounds "$rounds"
done
```

The driver defaults to three fresh processes per backend and size, with
backend order alternating across rounds. Use `--editor-cpu` and
`--server-cpu` to select different available logical CPUs. Each JSON
file contains per-version latencies and per-process peak RSS.

## Results

Rust and rust-analyzer 1.100.1 on an AMD EPYC 9V74. The editor and
server ran on separate logical CPUs. The 546 KB file ran three pairs.
The 2.05 MB file ran four pairs. Values are pooled p95 in milliseconds
for latency and median per-process peak RSS in MiB.

| File | Buffer | Highlights, edit / undo | Diagnostics, edit / undo | Peak RSS, editor / server |
|---|---|---:|---:|---:|
| 546 KB | Rope | 0.652 / 0.560 | 169.122 / 167.907 | 14.97 / 599.99 |
| 546 KB | Piece tree | 0.646 / 0.442 | 153.151 / 120.938 | 14.79 / 613.67 |
| 2.05 MB | Rope | 0.927 / 0.815 | 593.112 / 840.697 | 40.37 / 633.55 |
| 2.05 MB | Piece tree | 0.866 / 1.220 | 696.881 / 929.743 | 40.23 / 633.98 |

The rope is the production editor's storage. On the larger file its
undo highlight p95 was 33% lower, and its edit and undo highlight p95
were lower in three of four pairs. The piece tree had a lower pooled
highlight p95 for edits and used 0.14 MiB less editor RAM. It led on
the smaller file.

The large-file edit-to-LSP-change p95 was 86 µs for the rope and 106 µs
for the piece tree. The diagnostics took hundreds of milliseconds.
Across large-file pairs, per-process undo diagnostic p95 ranged from
448 to 1,144 ms for the rope and from 524 to 1,205 ms for the piece
tree. The standalone editor used the same parser and server for both
backends. Some runs overlapped build verification on the same machine,
including a WASM check early in the last pair. Use the diagnostic
measurements as end-to-end latency for these runs.
