# craft_ui against GPUI, zgui and egui

Measured on 2026-12-15; the inbox (§1) at `0979a6d`, the rest at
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
mounts and measures only the rows near the window; the others keep their
last heights, or the measured rows' mean (`holes::SHOWN_FROM_ROWS`); the
"all mounted" column turns that off
(`BC_SHOWN=all`). Each op is the model write and then every frame until
the window rests, all timed. Medians in ms; lower is better.

| op, 1,000 rows | craft_ui | craft_ui all mounted | zgui | egui |
|---|---:|---:|---:|---:|
| mount | **7.6** | 88 | 289 | 177 |
| edit one preview | 0.37 | **0.28** | 18.4 | 21.8 |
| move the selection | **0.020** | 0.066 | 0.82 | 20.4 |
| mark 10% read | **0.35** | 3.5 | 341 | 21.0 |
| insert at the top | 0.69 | **0.58** | 71 | 20.3 |
| remove one | **0.21** | 0.46 | 17.9 | 20.5 |
| filter to unread and back | **1.3** | 17.2 | 295 | 17.9 |
| resize | **0.67** | 15.0 | 156 | 29.2 |
| unmount | **0.52** | 5.4 | 392 | 1.6 |
| wheel step and its frames | **0.11** | 0.12 | 2.9 | 328 |
| pointer between rows | 0.017 | 0.041 | **0.013** | 65 |

| op, 5,000 rows | craft_ui | craft_ui all mounted | zgui | egui |
|---|---:|---:|---:|---:|
| mount | **8.9** | 497 | 1,651 | 979 |
| edit one preview | **0.13** | 0.31 | 16.1 | 127 |
| move the selection | **0.11** | 0.18 | 4.6 | 116 |
| mark 10% read | **0.74** | 23 | 1,357 | 117 |
| insert at the top | **0.72** | 0.79 | 273 | 116 |
| remove one | **0.21** | 2.3 | 79 | 116 |
| filter to unread and back | **1.5** | 112 | 1,392 | 104 |
| resize | **0.74** | 104 | 772 | 169 |
| unmount | **0.88** | 31 | 1,280 | 9.4 |
| wheel step and its frames | **0.11** | 0.53 | 13.7 | 1,747 |
| pointer between rows | **0.018** | 0.38 | 0.036 | 348 |

Heap held (counting allocator), MB:

| | craft_ui 1k | all mounted 1k | zgui 1k | egui 1k | craft_ui 5k | all mounted 5k | zgui 5k | egui 5k |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| after mount | 3.0 | 20.4 | 124 | 20.3 | 6.9 | 117 | 618 | 130 |
| peak at mount | 3.1 | 24.2 | 124 | 21.6 | 7.0 | 133 | 628 | 134 |
| after the ops | 3.5 | 28.4 | 377 | 20.6 | 7.6 | 153 | 1,155 | 131 |
| resident set | 13.8 | 52.1 | 419 | 38.2 | 17.4 | 206 | 1,206 | 175 |

First window in the process: craft_ui 3.9 ms, egui 4.3 ms, zgui 6.5–9.6 ms.

Reading it:

- **craft_ui is fastest of the three on every op** but the hover at 1k
  rows (zgui's), with rows windowed; a one-row edit costs the same at 1k
  and 5k rows (egui 22 → 127 ms, zgui flat but 30–70× higher).
- **Every op costs the rows it touches, not the list.** Rows out of the
  window keep their last heights (or the mean of those measured) until
  they show, so mount, resize and a mark measure only the window's rows,
  and the page scrolls by as much as rows above the reader change when
  they are measured. From 1k to 20k rows: mount 7.6 → 19 ms (the app
  copies every message in), resize 0.67 → 0.76, marking 100 rows 0.36 →
  0.49, filter 1.3 → 2.1; edit, remove, insert, select, scroll and hover
  flat; mark 10% grows with the rows it changes (n/10). The trade: below
  the window, the list's height is an estimate until its rows have
  shown, as a browser's `content-visibility: auto` is.
- **Heights by runs.** The list keeps heights by place, in a tree whose
  pieces are a measured row or a whole run of rows not yet measured: a
  20k-row list that showed 60 rows is a few dozen pieces, mounted in one
  step. Where a key is comes from the selection, which keeps its keys
  ranked, and the list replays its changes by place, or rebuilds from
  the measured rows alone when a filter flips half the rows. At 20k rows
  that took filter 4.7 → 2.1 ms, insert 1.7 → 0.8, unmount 4.8 → 3.1
  and mount 32 → 19; what is left in filter is the selection deciding
  which of the 20k entries pass.
- **egui pays the whole UI every frame**, as immediate mode does: every op,
  a hover and each frame of a smooth scroll cost the same 20 ms (1k rows)
  or 116 ms (5k). An app this size in egui would virtualize; its
  `show_rows` needs rows of one height, which these are not.
- **zgui** (Stylo CSS, retained) holds 40–150× craft_ui's memory and is slowest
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
1.7 ms); `ba6a978` measures only the rows that show (mark 0.67 ms). The
2026-12-12 figures also timed one frame per op, not every frame until
the window rests, as these do.

## Reproduce

```
cd ui && cargo test --release --test bench_compare -- --ignored --nocapture   # BC_SHOWN=all: every row mounted
cd ui/compare-zgui && cargo run --release     # BC_N=1000 for one size
cd ui/compare-egui && cargo run --release
cd ui/compare-gpui && cargo run --release
```
