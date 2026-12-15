# craft_ui against GPUI, zgui and egui

Measured on 2026-12-15 at `0d27f6f` (craft_flat the only layout engine),
on a 4-core Xeon at 2.30 GHz, Rust 1.100.1, release builds, one thread.
Each harness is in `ui/`: `tests/bench_compare.rs` (craft_ui),
`compare-zgui/`, `compare-egui/` and `compare-gpui/`. All run headless and
stop at each framework's display list: nothing is rasterized and no GPU
is used. All shape text in Inter.

## 1. The inbox (craft_ui, zgui, egui)

The same app in each: a top bar, a 12-item nav, filter chips, four stat
cards and a list of messages (avatar, sender, time, subject, a wrapped
preview of one to four sentences, tags, three buttons). Every row is
mounted (laid out, for egui). Each op is the model write and then frames
until the window rests. Medians in ms; lower is better.

| op, 1,000 rows | craft_ui | zgui | egui |
|---|---:|---:|---:|
| mount | 86 | 289 | 177 |
| edit one preview | **0.44** | 18.4 | 21.8 |
| move the selection | **0.03** | 0.82 | 20.4 |
| mark 10% read | **17.9** | 341 | 21.0 |
| insert at the top | **1.4** | 71 | 20.3 |
| remove one | **0.35** | 17.9 | 20.5 |
| filter to unread and back | 33.1 | 295 | **17.9** |
| resize | **0.70** | 156 | 29.2 |
| unmount | 1.1 | 392 | 1.6 |
| wheel step and its frames | **0.11** | 2.9 | 328 |
| pointer between rows | 0.020 | **0.013** | 65 |

| op, 5,000 rows | craft_ui | zgui | egui |
|---|---:|---:|---:|
| mount | **362** | 1,651 | 979 |
| edit one preview | **0.27** | 16.1 | 127 |
| move the selection | **0.16** | 4.6 | 116 |
| mark 10% read | **79** | 1,357 | 117 |
| insert at the top | **2.1** | 273 | 116 |
| remove one | **0.31** | 79 | 116 |
| filter to unread and back | 111 | 1,392 | **104** |
| resize | **0.69** | 772 | 169 |
| unmount | **2.1** | 1,280 | 9.4 |
| wheel step and its frames | **0.09** | 13.7 | 1,747 |
| pointer between rows | **0.015** | 0.036 | 348 |

Heap held (counting allocator), MB:

| | craft_ui 1k | zgui 1k | egui 1k | craft_ui 5k | zgui 5k | egui 5k |
|---|---:|---:|---:|---:|---:|---:|
| after mount | 9.7 | 124 | 20.3 | 27.2 | 618 | 130 |
| peak at mount | 11.3 | 124 | 21.6 | 32.4 | 628 | 134 |
| after the ops | 14.8 | 377 | 20.6 | 33.5 | 1,155 | 131 |
| resident set | 35.7 | 419 | 38.2 | 61.8 | 1,206 | 175 |

First window in the process: craft_ui 3.2 ms, egui 4.3 ms, zgui 6.5–9.6 ms.

Reading it:

- **craft_ui is fastest on every op but filter**, and its work on a
  one-row edit does not grow with the list (0.44 → 0.27 ms from 1k to 5k
  rows; egui 22 → 127, zgui flat but 40–60× higher).
- **egui pays the whole UI every frame**, as immediate mode does: every op,
  a hover and each frame of a smooth scroll cost the same 20 ms (1k rows)
  or 116 ms (5k). An app this size in egui would virtualize; its
  `show_rows` needs rows of one height, which these are not.
- **zgui** (Stylo CSS, retained) holds 13–35× the memory and is slowest
  on structural ops. Its hover is the best at 1k rows.
- **Filter is craft_ui's weak op**: egui beats it at both sizes. The stage
  timings (`BC_STAGES=1`) show why: a filter frame runs 15 layout rounds
  (8 for mark), rules that read layout writing values that need layout
  again, until it settles. Each round is cheap (1–2.5 ms at 1k rows); their
  number is the cost. This is ROADMAP §2 "Fast mount-all lists".

Caveats: egui has no font weights here (bold drawn regular) and does not
shape text (glyph advances and kerning); craft_ui and zgui shape with
HarfBuzz rules. egui's look follows the same sizes and colors with its own
widgets, not pixel for pixel. zgui runs single-threaded, as its default.

## 2. Counter and plain lists (craft_ui, GPUI)

`compare-gpui`: GPUI (gpui-pre 0.3.12, the snapshot GPUI-Kit builds on)
and craft_ui on the same counter and a list of rows, each frame's input,
state update, layout and paint into the display list. craft_ui "frames"
is what its canvas host does (replays only damaged operations); "full
paint" builds the whole scene every frame, as GPUI does. Medians in µs.

| ui | framework | mount | click | update | resize |
|---|---|---:|---:|---:|---:|
| counter | craft_ui frames | 222 | 43 | 27 | 29 |
| counter | craft_ui full paint | 202 | 38 | 25 | 25 |
| counter | GPUI | **128** | **30** | 27 | **24** |
| list 1,000 | craft_ui frames | 36,102 | **43** | **25** | **5,602** |
| list 1,000 | craft_ui full paint | 36,635 | 10,596 | 4,519 | 7,522 |
| list 1,000 | GPUI | **34,851** | 25,046 | 23,892 | 25,026 |
| list 1,000 | GPUI cached rows | 38,110 | 25,364 | 3,082 | 27,943 |
| list 10,000 | craft_ui frames | **396,924** | **48** | **31** | **61,217** |
| list 10,000 | craft_ui full paint | 429,190 | 142,514 | 63,144 | 91,120 |
| list 10,000 | GPUI | 527,102 | 436,174 | 438,727 | 473,642 |
| list 10,000 | GPUI cached rows | 514,318 | 438,457 | 69,057 | 430,125 |

GPUI is faster on the tiny counter (fixed per-frame overhead: craft_ui's
is about 100 µs more at mount and 10 µs per frame). On lists craft_ui's
frames are 500–9,000× faster per click or update, because a frame costs
what changed, not what is mounted; GPUI rebuilds its element tree and
scene each frame. Mount is even at 1k rows and 25% faster for craft_ui at
10k.

## 3. Binary size (from the deletion of craft_layout, same day)

| | craft_ui | GPUI |
|---|---:|---:|
| native hello world | 12.0 MB | 10.3 MB |
| native gallery / GPUI-Kit gallery | 19.7 MB | 43.0 MB |
| gallery wasm, after wasm-opt | 4.99 MB | 21.5 MB |

## 4. No regression from removing craft_layout

The inbox at 1k rows, at `f23e5bb` (before), `e94f99a` (removed, no
transforms) and `0d27f6f` (now), two runs each: every op within run-to-run
noise (mark 16.6–19.3 ms, filter 33.6–35.8 ms in all three; mount
71–102 ms, with no order among commits over three further runs of eleven
mounts each). The mark and filter numbers are higher than the
2026-12-12 zgui report's (2.1 and 11.8 ms) at all three commits, so that
change came before today.

## Reproduce

```
cd ui && cargo test --release --test bench_compare -- --ignored --nocapture
cd ui/compare-zgui && cargo run --release     # BC_N=1000 for one size
cd ui/compare-egui && cargo run --release
cd ui/compare-gpui && cargo run --release
```
