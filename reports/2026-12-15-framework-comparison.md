# craft_ui against GPUI, zgui and egui

Measured on 2026-12-15; the inbox (§1) at `0acdf66`, the rest at
`0d27f6f` (craft_flat the only layout engine),
on a 4-core Xeon at 2.30 GHz, Rust 1.100.1, release builds, one thread.
Each harness is in `ui/`: `tests/bench_compare.rs` (craft_ui),
`compare-zgui/`, `compare-egui/` and `compare-gpui/`. All run headless and
stop at each framework's display list: nothing is rasterized and no GPU
is used. All shape text in Inter.

## 1. The inbox (craft_ui, zgui, egui)

The same app in each: a top bar, a 12-item nav, filter chips, four stat
cards and a list of messages (avatar, sender, time, subject, a wrapped
preview of one to four sentences, tags, three buttons). zgui mounts every
row and egui lays every row out each frame. craft_ui, from 1,000 rows,
mounts only the rows near the window and measures the others beside it
(`holes::SHOWN_FROM_ROWS`); the "all mounted" column turns that off
(`BC_SHOWN=all`). Each op is the model write and then every frame until
the window rests, all timed. Medians in ms; lower is better.

| op, 1,000 rows | craft_ui | craft_ui all mounted | zgui | egui |
|---|---:|---:|---:|---:|
| mount | **80** | 94 | 289 | 177 |
| edit one preview | 0.54 | **0.46** | 18.4 | 21.8 |
| move the selection | **0.03** | 0.13 | 0.82 | 20.4 |
| mark 10% read | 17.5 | **5.0** | 341 | 21.0 |
| insert at the top | 1.3 | **0.78** | 71 | 20.3 |
| remove one | **0.33** | 0.63 | 17.9 | 20.5 |
| filter to unread and back | **1.7** | 19.3 | 295 | 17.9 |
| resize | 174 | **18.2** | 156 | 29.2 |
| unmount | **1.2** | 6.1 | 392 | 1.6 |
| wheel step and its frames | 0.11 | 0.12 | 2.9 | 328 |
| pointer between rows | 0.018 | 0.041 | **0.013** | 65 |

| op, 5,000 rows | craft_ui | craft_ui all mounted | zgui | egui |
|---|---:|---:|---:|---:|
| mount | **338** | 476 | 1,651 | 979 |
| edit one preview | **0.33** | 0.47 | 16.1 | 127 |
| move the selection | **0.18** | 0.23 | 4.6 | 116 |
| mark 10% read | 90 | **25** | 1,357 | 117 |
| insert at the top | 1.5 | **1.0** | 273 | 116 |
| remove one | **0.33** | 2.7 | 79 | 116 |
| filter to unread and back | **3.2** | 103 | 1,392 | 104 |
| resize | 825 | **103** | 772 | 169 |
| unmount | **3.6** | 31 | 1,280 | 9.4 |
| wheel step and its frames | 0.12 | 0.45 | 13.7 | 1,747 |
| pointer between rows | **0.018** | 0.33 | 0.036 | 348 |

Heap held (counting allocator), MB:

| | craft_ui 1k | all mounted 1k | zgui 1k | egui 1k | craft_ui 5k | all mounted 5k | zgui 5k | egui 5k |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| after mount | 9.7 | 20.4 | 124 | 20.3 | 27.3 | 117 | 618 | 130 |
| peak at mount | 11.3 | 24.2 | 124 | 21.6 | 32.4 | 133 | 628 | 134 |
| after the ops | 19.1 | 28.6 | 377 | 20.6 | 46.1 | 154 | 1,155 | 131 |
| resident set | 42.2 | 53.1 | 419 | 38.2 | 58.5 | 180 | 1,206 | 175 |

First window in the process: craft_ui 3.2 ms, egui 4.3 ms, zgui 6.5–9.6 ms.

Reading it:

- **craft_ui is fastest of the three on every op but resize** (and the
  hover at 1k rows, zgui's), with rows windowed; and a one-row edit costs the same at 1k and 5k rows (egui
  22 → 127 ms, zgui flat but 30–50× higher).
- **Windowing trades mark and resize for mount, filter and memory.** A
  row out of the window that changes (mark) is mounted beside it to be
  measured again, about 0.16 ms a row: 100 marked rows cost 17.5 ms
  where the mounted rows cost 5. A narrower window measures every row
  again, 64 a frame (about 10 ms each) so that no frame stalls: 16 frames
  at 1k rows, 78 at 5k. The total is what the table shows; the window
  answers within one frame and the scroll bar settles as the sweep ends.
  Rows filtered out keep their heights until they change, so filter and
  back is 1.7 ms against 19 with every row mounted.
- **egui pays the whole UI every frame**, as immediate mode does: every op,
  a hover and each frame of a smooth scroll cost the same 20 ms (1k rows)
  or 116 ms (5k). An app this size in egui would virtualize; its
  `show_rows` needs rows of one height, which these are not.
- **zgui** (Stylo CSS, retained) holds 6–40× the memory and is slowest
  on structural ops. Its hover is the best at 1k rows.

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

## 4. No regression from removing craft_layout; the mark and filter one

The inbox at 1k rows, at `f23e5bb` (before), `e94f99a` (removed, no
transforms) and `0d27f6f` (removed), two runs each: every op within
run-to-run noise (mark 16.6–19.3 ms, filter 33.6–35.8 ms in all three).
Those were higher than the 2026-12-12 zgui report's (2.1 and 11.8 ms).
A bisect names `a068b1f` (long template lists mount only the rows near
the window, from 1,000 rows): rows filtered out dropped their measured
heights and were measured again on the way back, and marked rows are
measured again. `0acdf66` keeps the heights of rows filtered out (filter
1.7 ms); mark stays at the cost of measuring the rows it changes. The
2026-12-12 figures also timed one frame per op, not every frame until
the window rests, as these do.

## Reproduce

```
cd ui && cargo test --release --test bench_compare -- --ignored --nocapture   # BC_SHOWN=all: every row mounted
cd ui/compare-zgui && cargo run --release     # BC_N=1000 for one size
cd ui/compare-egui && cargo run --release
cd ui/compare-gpui && cargo run --release
```
