# Editing the running Craft gallery

In a Linux debug build of the **full gallery**, changing a Tasks rule took
**58.2 ms** at the median from saving the file to the first frame with the
change. The p95 was **394.9 ms**. The new path limits the amount of Rust
that has to be compiled and the graph work on the host. Long pauses remain.

## Timing the actual edit

Ten cycles each changed the count expression, changed a private helper and
changed the count and title policy together. Each edit had an undo. All
60 saves in each run are included. The driver timed an atomic editor save
through the first frame marker, then independently validated the result.
No trial included a restart. The test used the native headless WebApp
at 1280 × 820. Frame timing ends at the host's rendered frame and excludes
physical display presentation.

| Ordinary primary window, 60 saves | Median | p95 | Worst |
|---|---:|---:|---:|
| Validate input, generate adapters and run rustc | 53.12 ms | 298.47 ms | 931.27 ms |
| Map library, verify manifest and resolve exports | 0.19 ms | 1.76 ms | 13.00 ms |
| First frame, including graph adoption | 3.75 ms | 54.86 ms | 582.36 ms |
| **Save to first frame** | **58.17 ms** | **394.94 ms** | **1,204.35 ms** |
| Save through validation | 76.68 ms | 413.91 ms | 1,605.42 ms |

Intervals overlap. Percentiles use nearest rank and include the first edit.
The first frame alone excludes background compilation. The complete
save-to-frame measurement includes the filesystem event, publication,
scheduling and observing the marker in the editor. Validation checks the
updated caption, progress accessibility value, draft, focus, element bounds
and sibling counters. The checks are timed separately.

| Kind of change | Saves | Median to first frame | Median through validation |
|---|---:|---:|---:|
| Count expression | 10 | 56.59 ms | 74.68 ms |
| Private helper | 10 | 58.02 ms | 75.79 ms |
| Count and submission policy | 10 | 60.19 ms | 78.87 ms |
| Undo | 30 | 58.57 ms | 77.53 ms |

The second run enabled the extra full repaint comparison in the primary
window. Its 60 saves took 77.37 ms median and 382.65 ms p95 to the first
frame, or 94.35 ms median and 543.08 ms p95 through validation. The
sleeping second window used the repaint check in both runs.

## What changed relative to Subsecond

The original dx 0.7.10 run put the tests and gallery in the editable
binary crate. For the control we kept dx and the same four edits but
moved the gallery into a resident library. A small executable passed
typed function pointers to the host. For the new path the host stayed
intact and only the declared rule module was compiled with rustc.

| Count change and undo, checked frames | Observations | Save through verification | Library size |
|---|---:|---:|---:|
| Earlier full-crate dx | 2 | 47,184 and 48,664 ms | ~341.83 MB |
| Split-crate dx | 2 | 985 and 1,490 ms | ~105 KB |
| Craft rule module | 20 | 94.40 ms median | 312,560 bytes |

The last row uses only the ten expression edits and their undos. These
runs differ in driver, machine load and sample count. The dx driver
measured from the previous successful check. The new driver timed the
editor directly, used two windows and rebuilt the entire rule file on
every save. Treat this as a workload comparison. The split alone removed
most of the delay. Even the smaller dx library was slower to produce.

These are warm edits. Building the full development host remains costly.
The split control took 356 seconds to build under concurrent work. The
final rule host took 327 seconds with some dependencies cached and two
build jobs. The conditions do not support a cold-start comparison.

## State, safety and memory

* Each rule library contains the count and title policy. The host packs
  task flags into 64-bit blocks, retains the vector and strings, and
  applies the requested title policy to the next submission. The rules
  take two named u64 arguments and return a u64. This is an explicit
  development interface for pure, trusted scalar computations.
* Each timed edit produced four layout evaluations and five or six painted
  elements. The sibling list and row mount counts stayed at four and ten
  across both windows. In the ordinary run RSS ranged from 152,528 to
  152,532 KiB across the 60 post-edit samples. This is application RSS.
  It excludes compiler processes and is not a leak proof.
* Five additional saves per run checked a comment-only edit, reversed
  argument names, a compiler error, the new Add behavior and restoration.
  The first three had zero layout evaluations and zero painted elements.
  Both pre-existing buttons used the new policy and reverted without
  losing drafts. The second window slept across the preceding edits.
* After the edit sequence each driver toggled a task, navigated, resized
  and ran the complete catalog in the same process. The catalog ran once
  after each sequence. The native drivers reported the existing French
  fallback diagnostics during the localization cases.

## Investigating slow frames

Slow frames clustered with unusually long compile and validation times.
In a separate run during other builds and gallery replays we sampled the
Linux main thread's schedstat counters around each edit and frame marker.
Across the five slowest frame intervals, wall times were 18.1–21.5 ms.
The main thread accrued 15.1–19.0 ms of runnable wait and 1.5–4.2 ms of
execution between observations. The observation interval also includes
waiting for the build. This establishes scheduling pressure during that
run. The original 582 ms frame was not instrumented with scheduler
counters, so its cause remains open. No observations were discarded.

## Verification

The split Subsecond control, pilot, both primary rule runs and the
scheduler diagnostic each passed
**1,467 of 1,467 gallery cases**. The Planes run passed 388 tests, and
all five opt-in cases passed separately with seed 1467 and a reduced
10,000-row, one-repeat scatter timing workload. Shared UI and scene
reload tests passed against the gallery dependencies. The desktop
example and WebGPU WASM gallery passed Cargo checks. Native loading is
Linux-only. The desktop window itself was not used for timing.

## Reproduction

Use a trusted Linux x86-64 checkout, an edition 2024 Rust toolchain, a
system linker and Python 3. Measurements used rustc 1.100.1 with LLVM
23.1.5, Cargo dev mode with debug assertions, debug info disabled,
incremental compilation disabled for the rule host, and a four-core CPU
quota. The two measured modes reused one host binary and ran in separate
processes. Other gallery replays paused while the main timings ran.

From ui/gallery run

```sh
python3 -B hot_reload/rules.py --repeats 10 --live-frames --output live.csv
python3 -B hot_reload/rules.py --repeats 10 --output checked.csv
python3 -B hot_reload/split.py
```

The last command needs dx 0.7.10. See ui/HOT_RELOAD.md for the interactive
desktop example. The observations directory contains the measured CSVs
and the earlier full-crate logs. The separate diagnostic CSV's execution
and run-queue deltas span the previous check through the next frame
marker, with child CPU counters at kernel tick resolution.
