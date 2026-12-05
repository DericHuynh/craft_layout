# Chrome comparison

The same trees of boxes, laid out by Chromium's layout engine (Blink's LayoutNG) and by craft, with every rectangle compared before any time is.

```sh
python3 benchmarks/chrome/workloads.py target/chrome-bench        # the trees: XML for craft, HTML for Chrome, the scenarios
taskset -c 4,5 node benchmarks/chrome/chrome.mjs target/chrome-bench   # headless Chromium over the DevTools protocol
taskset -c 4 cargo bench --bench chrome_compare -- target/chrome-bench
python3 benchmarks/chrome/compare.py target/chrome-bench          # rectangles, then times (--markdown for the table below)
```

It needs `chromium` on the path (or `--chrome <binary>`, or `$CHROME`) and Node 22 or later, for its built-in WebSocket. Nothing is installed. [Generator](workloads.py) · [Chrome driver](chrome.mjs) · [craft driver](../../benches/chrome_compare/main.rs) · [Comparison](compare.py) · [Recorded results](results.tsv)

## Method

**One description, two engines.** `workloads.py` writes each tree twice from one description: as a Taffy-style XML fixture and as an HTML page whose inline styles are the same properties over Taffy's base stylesheet (`display: flex` and `box-sizing: border-box` on every `div`). craft reads the XML through the conformance translator ([`tests/conformance/translate.rs`](../../tests/conformance/translate.rs)), the CSS-to-craft mapping the browser conformance suite scores against 6,604 Chrome-generated fixtures. No craft parameter is written by hand for this benchmark.

**Same layout first.** Both drivers record every box's rectangle in three states: as built, after the root's width changes, and after the local edit. `compare.py` refuses a workload whose rectangles differ by more than 0.05 px anywhere. Blink lays out in 1/64 px units and craft in `f32`; the largest difference in the recorded run is 0.0245 px (the nested panels; the application shell differs by 0.0031 px), and the other six workloads agree exactly. Each driver also checks that its edits undo, and craft's that an edited tree equals a tree built with the edit.

**Three scenarios**, each replayed by both:

| Scenario | Chrome | craft |
| --- | --- | --- |
| `cold` | A new copy of the tree is cloned and attached; the first forced layout is timed. 60 runs. | A new tree is built; its first `solve_layout` is timed, which captures the dependency graph. 60 runs. |
| `resize` | The root's `width` alternates between two values (the second three quarters of the first), with a forced layout after each. 400 frames after 16 warm-up frames. | The same parameters change through `update_node_params`, then `solve_layout`. Both are timed. |
| `edit` | One box in the middle of the tree alternates one property (the table below). | The same. |

**What is timed in Chrome.** The driver runs each loop under tracing and sums the durations of Blink's own `Layout` trace events (`devtools.timeline`) between user-timing marks placed around each forced layout (`document.body.offsetHeight`). That is the layout phase alone: it starts after style has been resolved and the layout tree attached, and ends before paint. Style (`UpdateLayoutTree` events) is summed separately and shown as "with style", since a page pays for both and craft has no style phase. Each loop also runs once untraced, timing the same windows by `performance.now()`. Mean against mean, that wall-clock time is within 10% of the traced style and layout together in 26 of the 30 rows, and within 4% at the median, so tracing does not inflate the durations. The other four are edits under 250 µs, where about 20 µs of script per iteration shows ([`results.tsv`](results.tsv), `chrome_untraced_wall_us`, a median where the comparison here is of means).

**What is timed in craft.** `Instant` around `solve_layout_with_measure`, plus the `update_node_params` calls for `resize` and `edit`, so change detection and seeding count. Reading rectangles is outside the timer on both sides.

## Workloads

Empty boxes only, sized by CSS: the engines are compared on box layout, not on text.

| Workload | Tree | `edit` |
| --- | --- | --- |
| `list` | A column of rows, each a flex row of an icon, a growing column of two lines, one to three tags, a field and a button, centered; CSS's defaults (`flex-shrink: 1`, `min-width: auto`) throughout. | A line's `height`, 14 px ↔ 34 px: its row grows and the rows after it move. |
| `panels` | Nested splits three wide, alternating rows and columns, every pane `flex: 1 1 0` with `min-width: 0`, padding and gaps. | A pane's `flex-grow`, 1 ↔ 2: a splitter drag. |
| `chips` | A `flex-wrap` container of fixed-size items of 90 different widths, between a header and a footer. | An item's `width`, 60 px ↔ 140 px: the lines after it break again. |
| `cards` | A grid of `repeat(4, 1fr)` columns and content-sized rows; each card a column of four parts. | A card's image `height`, 80 px ↔ 160 px: its row grows. |
| `app` | An application shell: header, a 240 px sidebar, a main column (a wrapping toolbar over a list), a 300 px property panel. | The sidebar's `width`, 240 px ↔ 64 px: the main column widens. |

Each comes at about 1,000 and about 10,000 boxes.

### Again on 2026-12-05

Same machine and Chromium. craft is the working tree on top of `810d876`; the rectangles agree on every workload. To remove run-order effects, each workload ran in its own craft process (`--filter`): the heap state earlier workloads leave makes `list_1k`'s cold time about 25% slower in a full run. Times are medians in microseconds. Geometric means: cold 1.6×, resize 4.4×, edit 2.6× (3.0×, 7.0× and 5.0× on 2026-12-01).

| --- | ---: | --- | ---: | ---: | ---: | ---: |
| `list_1k` | 1,000 | cold | 1,913 | 3,940 | 772.3 | 2.5× |
| `list_1k` | 1,000 | resize | 854 | 875 | 259.0 | 3.3× |
| `list_1k` | 1,000 | edit | 140 | 164 | 108.2 | 1.3× |
| `list_10k` | 10,000 | cold | 18,192 | 36,576 | 13,178.0 | 1.4× |
| `list_10k` | 10,000 | resize | 10,122 | 10,185 | 2,189.8 | 4.6× |
| `list_10k` | 10,000 | edit | 772 | 797 | 1,051.3 | 0.7× |
| `panels_1k` | 1,093 | cold | 1,426 | 3,669 | 1,448.2 | 1.0× |
| `panels_1k` | 1,093 | resize | 1,490 | 1,512 | 236.6 | 6.3× |
| `panels_1k` | 1,093 | edit | 47 | 76 | 4.7 | 9.9× |
| `panels_10k` | 9,841 | cold | 12,026 | 30,569 | 16,481.0 | 0.7× |
| `panels_10k` | 9,841 | resize | 14,128 | 14,184 | 2,426.5 | 5.8× |
| `panels_10k` | 9,841 | edit | 93 | 121 | 5.7 | 16.2× |
| `chips_1k` | 1,004 | cold | 1,432 | 3,464 | 913.7 | 1.6× |
| `chips_1k` | 1,004 | resize | 684 | 704 | 224.6 | 3.0× |
| `chips_1k` | 1,004 | edit | 693 | 714 | 220.8 | 3.1× |
| `chips_10k` | 10,004 | cold | 14,145 | 33,566 | 13,210.3 | 1.1× |
| `chips_10k` | 10,004 | resize | 7,233 | 7,291 | 2,458.4 | 2.9× |
| `chips_10k` | 10,004 | edit | 7,256 | 7,311 | 2,419.8 | 3.0× |
| `cards_1k` | 1,003 | cold | 3,368 | 5,534 | 1,530.0 | 2.2× |
| `cards_1k` | 1,003 | resize | 1,515 | 1,539 | 280.6 | 5.4× |
| `cards_1k` | 1,003 | edit | 216 | 238 | 185.2 | 1.2× |
| `cards_10k` | 10,012 | cold | 31,718 | 51,395 | 18,892.7 | 1.7× |
| `cards_10k` | 10,012 | resize | 16,852 | 16,902 | 3,585.0 | 4.7× |
| `cards_10k` | 10,012 | edit | 1,714 | 1,742 | 2,829.9 | 0.6× |
| `app_1k` | 1,047 | cold | 2,682 | 4,986 | 1,172.6 | 2.3× |
| `app_1k` | 1,047 | resize | 764 | 788 | 209.1 | 3.7× |
| `app_1k` | 1,047 | edit | 822 | 842 | 218.2 | 3.8× |
| `app_10k` | 9,747 | cold | 25,032 | 44,416 | 12,654.2 | 2.0× |
| `app_10k` | 9,747 | resize | 9,392 | 9,440 | 2,262.8 | 4.2× |
| `app_10k` | 9,747 | edit | 9,516 | 9,570 | 2,336.8 | 4.1× |

craft is slower than on 2026-12-01, and the cause is craft's, not the comparison's. Measured back to back on `list_1k` (`--filter`, separate builds, cold and edit in µs):
- `88b9850` (recorded above): 655, 56.
- **`db40ce9`, the engine's lengths switched to `Lu` (integer units): 800, 108.** The edit doubles here.
- Cold creeps up from `e06b708` (740) to `41be9ee` (1,035).
- R3a (`8420ad8`, nested parameter parts): 1,330 cold. The working tree is about 1,070.

Wall-clock time of cold runs varies by build (binary layout, allocator state) well beyond the 4% seen on larger runs. Compare builds by instruction counts (callgrind) before acting on a cold difference. Between the working tree and `810d876` they are within 0.5%.

## Verified fixtures

The five synthetic workloads above, again across every case the test suites have verified craft lays out as Chrome does:
- the Taffy fixtures in `tests/conformance/passing.txt`;
- the web-platform-tests cases in `tests/wpt/passing.txt`;
- the traversal fixtures (`tests/traversal`).

```sh
python3 benchmarks/chrome/fixtures.py target/chrome-fixtures             # cases: XML for craft, one HTML page of templates for Chrome
taskset -c 4,5 node benchmarks/chrome/fixtures.mjs target/chrome-fixtures
taskset -c 4 cargo bench --bench chrome_fixtures -- target/chrome-fixtures
python3 benchmarks/chrome/fixtures_compare.py target/chrome-fixtures --markdown
```

**One description, two engines.** Each case is the translator's XML; Chrome gets the same tree as HTML, each attribute as an inline CSS property over Taffy's base stylesheet. Viewports are definite where the case's is, else 1,000,000 px wide, as craft's unbounded window.

**Equal on the timed trees.** Both drivers record every box's rectangle on the tree they time. Chrome's are fractional, from `getBoundingClientRect`; craft runs without pixel rounding. `fixtures_compare.py` counts a case only when all of its rectangles agree within 0.05 px. A suite passing a case is not enough: its tolerance is wider, and its tree differs (rounded, or in the page's context).

**What is timed.** As in the cold scenario above:
- Chrome: a new copy of the case is attached (cloned from a `<template>` in the head, so the body holds nothing else); the forced layout's `Layout` trace events are timed, and its `UpdateLayoutTree` events separately as "with style".
- craft: a new tree is built (untimed); its first `solve_layout_with_measure` is timed, dependency graph capture included.

Both take the median of 15 runs after 2 warm-up runs.

Recorded 2026-12-05 on the same machine, with Chromium 156.0.8078.79 and craft at the working tree on top of `319b8c6`. Times are medians per case in microseconds; ratios are geometric means over cases.

| suite | cases | equal | boxes (median) | Chrome layout µs | with style | craft µs | Chrome layout / craft | with style / craft |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| conformance | 5,062 | 5,054 | 3 | 48.0 | 100.0 | 8.24 | 5.4× | 10.8× |
| wpt | 2,236 | 2,211 | 4 | 46.0 | 99.0 | 10.27 | 4.8× | 9.9× |
| traversal | 43 | 39 | 3 | 78.0 | 129.0 | 9.57 | 7.4× | 12.8× |
| all | 7,341 | 7,304 | 3 | 48.0 | 99.0 | 8.73 | 5.2× | 10.6× |
| 1–3 boxes | | 3,693 | 3 | 43.0 | 91.0 | 6.29 | 6.6× | 13.3× |
| 4–7 boxes | | 3,030 | 5 | 50.0 | 103.0 | 11.04 | 4.5× | 9.1× |
| 8–15 boxes | | 547 | 10 | 58.0 | 122.0 | 26.05 | 2.6× | 5.3× |
| 16+ boxes | | 34 | 18 | 84.0 | 165.5 | 27.48 | 3.2× | 6.4× |

The cases are small: most fixtures test one rule on a few boxes.
- Chrome's first layout costs about 40 µs whatever the tree. That is a fixed cost of the document's layout pass.
- craft's grows with the tree: about 2.5 µs a box at 10 boxes, against about 0.6 µs a box for the 1,000-box `list_1k` above. Capturing the dependency graph dominates on small trees.
- The ratio therefore shrinks with size, and the synthetic workloads above measure the scale that matters for applications.

## Results

Recorded 2026-12-01 on a Ryzen 7 5800H (Linux 7.3, performance governor), Chromium 156.0.8078.79 (Arch's package) and craft at the working tree of that day, built by `cargo bench` with the default profile (rustc 1.100 nightly). Medians, in microseconds.

| Workload | Boxes | Scenario | Chrome layout | with style | craft | Chrome layout / craft |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| `list_1k` | 1,000 | cold | 1,787 | 3,742 | 575.5 | 3.1× |
| `list_1k` | 1,000 | resize | 803 | 822 | 179.0 | 4.5× |
| `list_1k` | 1,000 | edit | 85 | 102 | 55.5 | 1.5× |
| `list_10k` | 10,000 | cold | 16,351 | 33,741 | 6,086.1 | 2.7× |
| `list_10k` | 10,000 | resize | 8,514 | 8,566 | 1,883.4 | 4.5× |
| `list_10k` | 10,000 | edit | 656 | 676 | 521.4 | 1.3× |
| `panels_1k` | 1,093 | cold | 1,278 | 3,408 | 585.8 | 2.2× |
| `panels_1k` | 1,093 | resize | 1,349 | 1,367 | 268.5 | 5.0× |
| `panels_1k` | 1,093 | edit | 43 | 69 | 3.8 | 11.2× |
| `panels_10k` | 9,841 | cold | 10,588 | 28,053 | 5,224.9 | 2.0× |
| `panels_10k` | 9,841 | resize | 12,196 | 12,222 | 2,526.4 | 4.8× |
| `panels_10k` | 9,841 | edit | 86 | 112 | 4.3 | 19.9× |
| `chips_1k` | 1,004 | cold | 1,344 | 3,278 | 300.1 | 4.5× |
| `chips_1k` | 1,004 | resize | 635 | 654 | 54.3 | 11.7× |
| `chips_1k` | 1,004 | edit | 608 | 626 | 53.6 | 11.3× |
| `chips_10k` | 10,004 | cold | 12,060 | 29,257 | 3,508.5 | 3.4× |
| `chips_10k` | 10,004 | resize | 6,278 | 6,310 | 535.1 | 11.7× |
| `chips_10k` | 10,004 | edit | 6,169 | 6,196 | 540.8 | 11.4× |
| `cards_1k` | 1,003 | cold | 2,867 | 4,742 | 822.5 | 3.5× |
| `cards_1k` | 1,003 | resize | 1,362 | 1,380 | 142.7 | 9.5× |
| `cards_1k` | 1,003 | edit | 196 | 215 | 84.1 | 2.3× |
| `cards_10k` | 10,012 | cold | 27,746 | 45,480 | 8,489.4 | 3.3× |
| `cards_10k` | 10,012 | resize | 14,570 | 14,597 | 1,546.2 | 9.4× |
| `cards_10k` | 10,012 | edit | 1,536 | 1,555 | 1,091.7 | 1.4× |
| `app_1k` | 1,047 | cold | 2,236 | 4,267 | 671.7 | 3.3× |
| `app_1k` | 1,047 | resize | 641 | 660 | 96.9 | 6.6× |
| `app_1k` | 1,047 | edit | 712 | 731 | 106.1 | 6.7× |
| `app_10k` | 9,747 | cold | 21,042 | 38,391 | 6,703.3 | 3.1× |
| `app_10k` | 9,747 | resize | 7,699 | 7,720 | 1,005.2 | 7.7× |
| `app_10k` | 9,747 | edit | 7,891 | 7,917 | 996.9 | 7.9× |

Geometric means of Chrome's layout time over craft's, across the ten workloads: **3.0×** for a first layout, **7.1×** for a resize, **5.0×** for a local edit. Against Chrome's style and layout together, a first layout is 6.4× (style is about half of Chrome's first layout and a few percent of its later ones).

Where the two are closest is an edit that moves most of the tree without resizing it: a line growing in the middle of `list` (1.3× to 1.6×) or a row growing in `cards` (1.3× to 2.3×). craft reruns the sizing of what changed and then places every box after it again, and that placement is most of its time there; Blink reuses the fragments of the rows that only moved. Where they are furthest apart is an edit that stays local (`panels`, 11× to 19×: craft's cost does not grow with the tree, Chrome's doubles from 1,000 to 10,000 boxes) and a wrap (`chips`, 11× to 12×).

## What this does not show

- **Text.** Every box is empty. Shaping and line breaking dominate a real page's layout in Chrome, and craft's engine measures text through a host callback, so neither is exercised.
- **The rest of a frame.** Chrome's numbers leave out style (shown separately), paint and compositing. craft's leave out whatever a host does around the solve.
- **Equal work.** Blink produces an immutable fragment tree, tracks overflow for scrolling, and supports all of CSS (writing modes, fragmentation, floats, tables); each box costs it more by design. craft computes rectangles for the layouts it has. The comparison is of two engines given the same job, not of two implementations of the same specification.
- **CSS that craft's translation lacks.** The workloads stay inside what the conformance translator maps. Writing them found one gap, since closed: CSS keeps a growing flex item (`flex: 1 1 0`) at least as wide as its content (`min-width: auto`) and shrinks its siblings instead, and the translator gave a growing item no such floor, so the first `app` tree came out 22 px narrower in one column at the resized width. Growing items now translate with craft's automatic minimum ([`translate.rs`](../../tests/conformance/translate.rs), `Parent::Flex`): the workloads use CSS's defaults throughout, and four more of Taffy's flex fixtures pass (2,953).
- **The web.** craft runs natively here. In V8 as WebAssembly it runs the application workloads about 1.6 times slower ([application benchmarks](../real_workloads/README.md)).
- **Other machines and builds.** One laptop CPU, Arch's Chromium build, the default `cargo bench` profile.
