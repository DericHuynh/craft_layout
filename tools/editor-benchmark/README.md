# Project editor replay

The replay opens the UI and reactive source trees from a fixed Craft checkout.
Each adapter builds an editor with a project toolbar, a virtualized source
explorer, a syntax-colored document, and a scrollable viewport. Project opens
enumerate real directories, and first opens read the source from disk. The UI
project opens the text input implementation, scrolls six times by 120 px,
commits a 17-character comment one character at a time, switches files, and
returns to the edited buffer. The replay then opens the reactive project and
its largest measured source file. It checks the selected project, the file
bytes, scroll movement, the exact insertion offset, and the retained edit.

Craft and Rune use their kit code editors. GPUI uses its native uniform list,
text shaping, scene output, and focused input handler with the same
incremental highlighter library that Rune uses. All three load the same font
asset and use a 1024 × 768 viewport. Craft returns its canvas command buffer,
GPUI builds a headless scene, and Rune emits native instances with retained
paint. Timings end when the scene work and pending input have settled. Scene
counts are reported because adapters can emit different numbers of frames.

## Build and measure

Use Rust 1.100.1 and the Rune checkout pinned in `build.sh`.
Run the script from this repository and pass a build directory and that Rune
checkout. An optional third argument selects the Craft checkout to build.
Without a Rune checkout, the script builds Craft's adapter alone.

```sh
tools/editor-benchmark/build.sh /workspace/editor-build /path/to/rune
EDITOR_WARMUP=2 EDITOR_SAMPLES=10 CRAFT_THREADS=1 taskset -c 4 \
    /workspace/editor-build/target-craft/release/editor-craft /path/to/fixed-craft-fixture \
    > craft.txt
EDITOR_WARMUP=2 EDITOR_SAMPLES=10 taskset -c 4 \
    /workspace/editor-build/target-gpui/release/editor-gpui /path/to/fixed-craft-fixture \
    > gpui.txt
EDITOR_WARMUP=2 EDITOR_SAMPLES=10 taskset -c 4 \
    /workspace/editor-build/target-rune/release/editor-rune /path/to/fixed-craft-fixture \
    > rune.txt
python3 tools/editor-benchmark/summarize.py Craft=craft.txt GPUI=gpui.txt Rune=rune.txt
```

Use the same fixture revision in every run and an idle logical CPU. The
fixtures in the recorded comparison are from `046ed83`. Cold app startup
comes from the first replay of a fresh process with `EDITOR_WARMUP=0`.
The operating system's disk cache stays in its normal state.

Set `EDITOR_TRACE=1` on Craft to collect phase timings in a separate run.
Trace spans nest, so parent and child durations cannot be summed. Set
`EDITOR_FRAME_CHECK=1` to check incremental frames against full repaints in a
correctness run.

## Replay after edit transactions

Two batches ran the unchanged replay on the fixed `046ed83` checkout,
with release builds pinned to one logical AMD EPYC 9V74 CPU and one Craft
scene worker. Each binary contributed 160 warm and 16 fresh-process
replays. The order rotated across runs. The Craft baseline is `main` at
`10a0c2a`, which already includes edit transactions. Values are warm p50
in milliseconds. The speedup divides the lower of the GPUI and Rune
medians by Craft's median.

| Operation | Craft | Main | GPUI | Rune | Speedup |
|---|---:|---:|---:|---:|---:|
| Start app | 0.672 | 0.695 | 0.531 | 1.353 | 0.79× |
| Open UI project | 1.602 | 1.624 | 1.499 | 6.542 | 0.94× |
| Open editor source | 1.070 | 1.024 | 3.523 | 35.625 | **3.29×** |
| Scroll one wheel step | 0.204 | 0.470 | 1.558 | 0.657 | **3.22×** |
| Commit one character | 0.693 | 0.693 | 1.332 | 0.848 | 1.22× |
| Switch file | 1.047 | 1.012 | 2.812 | 37.791 | **2.69×** |
| Reopen edited file | 0.984 | 0.940 | 2.304 | 20.758 | **2.34×** |
| Switch project | 1.072 | 1.071 | 0.728 | 13.265 | 0.68× |
| Open large source file | 1.180 | 1.138 | 3.235 | 52.028 | **2.74×** |
| **Total timed replay** | **21.963** | **22.273** | **51.072** | **191.930** | **2.33×** |

The larger reusable row band reduced the median wheel step by 57% from
`main`. Its p95 was 0.638 ms, compared with 0.622 ms on `main`. The median
warm replay improved by 1.4% over `main`, while its p95 rose from 25.445 ms
to 32.029 ms. The first batch had a higher tail on several operations.
The repeat run measured a 21.820 ms warm median and a 25.571 ms p95 for
Craft, compared with 22.399 ms and 25.583 ms on `main`.

Cold replay medians were 33.710 ms for Craft, 32.624 ms on `main`, 53.803 ms
for GPUI, and 239.130 ms for Rune. Startup improved from 1.917 ms to 1.231 ms
at the cold median. The full cold replay was 1.60× as fast as GPUI.

Five warm operations meet the 2× target. Startup and project changes spend
time building or laying out the scene, shaping labels, and painting. A
character commit still flows through the `String` binding and refreshes
viewport syntax and paint. The [large-file storage replay](storage/README.md)
compares the persistent rope and piece tree in isolation. The application
numbers above use the existing editor storage. See the [editor document
plan](../../ui/docs/design/EDITOR_DOCUMENT.md) for the integration steps.

The native editor, text, host, and paint checks passed 435 tests. The compact
WASM library check and full-repaint comparison passed. The Craft replay
also passed frame checking with four scene workers.

## Paired viewport cleanup replay

The viewport cleanup and active-row paint fix used the same adapters,
toolchain, fixture, and CPU as the viewport replay below. The previous
Craft binary ran alongside the new binary, GPUI, and Rune. Their order
rotated across eight rounds. Each framework contributed eight fresh-process
replays and 80 warm replays after two warmups per process.

| Total replay, ms | Craft cleanup | Prior Craft | GPUI | Rune |
|---|---:|---:|---:|---:|
| Warm p50 | 21.274 | 23.290 | 48.782 | 187.558 |
| Warm p95 | 23.013 | 26.060 | 54.804 | 483.727 |
| Cold p50 | 30.764 | 34.188 | 52.295 | 245.244 |

Craft completed the warm replay 2.29× as fast as GPUI. Its cold median
fell 10.0% against the prior Craft binary in the paired run. Warm character
commits fell from 0.770 ms to 0.674 ms at the median. Wheel steps rose from
0.380 ms to 0.466 ms. GPUI's median wheel step was 1.528 ms.

The editor uses one viewport calculation for syntax, text, and gutter
rows. The accessible value and rendered code preserve literal source
characters. The active-row fill now paints behind the glyphs. The native
editor, text, bidi, translation, and repaint checks passed 394 tests. The
compact WASM check and full-repaint replay passed. The [editor document
plan](../../ui/docs/design/EDITOR_DOCUMENT.md) covers edit transactions,
a persistent document buffer, and resumable syntax.

## Earlier results before viewport rendering

Rust 1.100.1 optimized builds, pinned to one logical AMD EPYC 9V74 CPU.
Craft used one scene worker. The baseline and optimized Craft builds both
included the preceding reactive graph changes. The cold comparison took
one replay from each of three fresh processes per build. Its elapsed time
covers the timed steps in the replay and excludes correctness checks and
the setup that puts each editor's caret at the same source byte.

| Fresh-process median, ms | Craft baseline | Craft optimized | GPUI | Rune |
|---|---:|---:|---:|---:|
| Start app | 7.114 | 1.350 | 3.063 | 13.550 |
| Open UI project | 2.297 | 2.320 | 2.382 | 9.485 |
| Open 1,842-line file | 578.820 | 65.680 | 5.395 | 48.207 |
| Scroll one wheel step | 1.693 | 0.553 | 1.664 | 0.726 |
| Commit one character | 532.972 | 8.692 | 1.347 | 0.878 |
| Open large source file | 1,725.428 | 117.086 | 3.366 | 66.005 |
| Total timed replay | 12,702.972 | 405.611 | 59.410 | 244.138 |

The warm replay pooled 30 samples per build across three fresh processes,
with two full warmups per process. Each replay records six wheel steps
and 17 committed characters. Values are p50 / p95 in milliseconds.

| Warm replay | Craft optimized | GPUI | Rune |
|---|---:|---:|---:|
| Start app | 0.896 / 1.185 | 0.542 / 2.437 | 1.359 / 2.358 |
| Open UI project | 2.299 / 2.775 | 1.528 / 6.037 | 6.556 / 8.241 |
| Open editor source | 22.332 / 28.826 | 3.633 / 11.832 | 35.999 / 41.767 |
| Scroll one wheel step | 0.639 / 1.208 | 1.574 / 6.796 | 0.670 / 0.958 |
| Commit one character | 8.618 / 12.530 | 1.346 / 3.846 | 0.843 / 3.574 |
| Switch file | 10.960 / 12.986 | 2.910 / 14.248 | 38.637 / 78.379 |
| Reopen edited file | 23.541 / 26.598 | 2.256 / 8.375 | 21.024 / 29.166 |
| Switch project | 3.184 / 3.891 | 0.763 / 2.880 | 13.243 / 19.938 |
| Open large source file | 42.102 / 59.438 | 3.378 / 16.854 | 53.602 / 164.158 |
| Total timed replay | 264.688 / 508.215 | 52.762 / 209.403 | 195.955 / 428.856 |

Craft emitted one scene per timed step. GPUI emitted one or two for a
committed character and one for the other steps. Rune emitted 27–48
scenes while opening or switching a project or file, and two or three
on each warm wheel step. Those scenes count toward elapsed time.

The optimized Craft replay took 1/31 of its baseline time in the cold
comparison. Cold startup reached 2.27× the speed of the next-fastest app.
GPUI led the complete replay. Craft's warm replay still took 5.0× GPUI's
time. Full-document syntax analysis, shaping, and paint segment rebuilds
account for the largest remaining costs on file opens and edits.

### Rendering changes

The painter now indexes style spans by byte range and keeps the first
matching style when spans overlap. Shaping visits intersecting font runs
in paragraph order and looks up shaped paragraphs with borrowed cache
keys. Syntax highlighting builds style ranges directly over one copy of
the document string. Empty editors initialize syntax on the first source
they display.

Long text glyph runs are grouped into row bands and the incremental
emitter skips runs outside the damage and clip. On a large clipped
document change, the damage can cover the visible text instead of diffing
both full glyph sequences. The project replay passed full-repaint
checking. The native library, editor, text spans, and repaint suites
passed 328 tests, and the compact WASM library check passed.

## Viewport replay results

The same adapters and fixed `046ed83` fixtures ran on one logical AMD
EPYC 9V74 CPU, with one Craft scene worker. Across two batches, each
framework ran eight cold processes and 80 measured warm replays with
two warmups per process. The table reports warm and cold medians in
milliseconds. Each replay starts a new app. Cold replays also start a
fresh process.

| Operation | Craft warm / cold | GPUI warm / cold | Rune warm / cold |
|---|---:|---:|---:|
| Start app | 0.715 / 1.413 | 0.575 / 3.144 | 1.422 / 6.781 |
| Open UI project | 1.722 / 2.217 | 1.631 / 2.027 | 6.763 / 9.336 |
| Open editor source | 1.209 / 5.249 | 3.676 / 4.937 | 37.380 / 46.427 |
| Scroll one wheel step | 0.467 / 0.826 | 1.690 / 1.703 | 0.676 / 0.683 |
| Commit one character | 0.838 / 0.942 | 1.412 / 1.393 | 0.876 / 0.847 |
| Switch file | 1.128 / 1.759 | 2.978 / 3.411 | 39.404 / 44.325 |
| Reopen edited file | 1.078 / 1.171 | 2.428 / 2.711 | 21.686 / 25.706 |
| Switch project | 1.181 / 1.290 | 0.827 / 0.798 | 13.659 / 13.696 |
| Open large source file | 1.433 / 2.051 | 3.524 / 3.561 | 53.193 / 58.101 |
| **Total timed replay** | **26.189 / 41.845** | **54.688 / 62.445** | **200.314 / 227.472** |

Craft finished the warm replay 2.09× as fast as GPUI and 7.65× as fast
as Rune at the median. The two batches each reached 2.11× against GPUI.
Warm replay p95 was 37.711 ms for Craft, 69.578 ms for GPUI, and
341.412 ms for Rune. Craft finished the pooled cold replay 1.49× as fast
as GPUI. Cold timings varied more across process launches.

In a separate trace, Craft opened the 106,897-byte and 173,844-byte
source files with syntax prefixes of 1,973 bytes and 2,154 bytes. Each
open shaped 46 source rows and 46 gutter rows. Frame checking against
full repaints passed. The native library, editor, text spans, and repaint
suites passed 335 tests. The syntax suite passed 58 tests, with three
JavaScript, TypeScript, and Markdown corpus checks blocked by missing
fixtures. The compact WASM library check passed.

### Viewport rendering and incremental edits

The editor now shares each document revision between layout and paint. The
line index scans the changed bytes for line breaks and moves the retained
offsets. Unwrapped source and gutter text shape the visible rows with
overscan. Caret, keyboard navigation, and platform text input can request
extra rows independently. Accessibility and selection still use the full
buffer. Horizontal extent grows as lines are measured during a revision.

The grammar-backed highlighter keeps a parsed prefix through the visible
rows and enough lookahead to finish a crossing lexical token. It reuses
lexer checkpoints, syntax subtrees, and captures left valid by edits.
Queries and style spans cover the visible band. The fallback tokenizer
reads the prefix for lexical context and emits styles for the same band.

Rune's highlight session also advances parsing to a requested boundary.
GPUI's uniform list only lays out visible rows. Craft's first jump into an
unparsed region can still take time proportional to the preceding source.
Starting at an arbitrary line would lose multiline tokens and parser
state. A larger editor architecture could store byte- and line-counted
chunks in a rope and persist parser frontiers at validated boundaries.
Craft's syntax engine already has rules for stitching speculative regions
when their starting grammar states agree, documented in
[`syntax/DESIGN.md`](../../syntax/DESIGN.md). Reusing those boundaries
would make revisits cheap and allow indexing farther regions in the
background. The current `String` binding still requires a document copy
and can move the suffix on edit. A rope-backed editing API would remove
that cost from the internal path and retain the binding for callers that
need a complete string.

### Earlier Craft phase trace before viewport rendering

Separate first-replay traces with timing spans enabled, in milliseconds.
The edit and scroll rows give the median span within that replay.

| Operation and phase | Before | After |
|---|---:|---:|
| Open editor source, rebuild paint | 517.908 | 5.350 |
| Commit a character, rebuild paint | 527.548 | 4.133 |
| Scroll one wheel step, emit paint | 0.725 | 0.132 |
| Open large source file, rebuild paint | 1,685.492 | 9.950 |
| Open large source file, apply shaping | 85.157 | 96.373 |
