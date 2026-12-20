# Enterprise authorization benchmark

Run the [headless document approvals workload](../../compare-gpui/src/auth.rs) from the repository root with the following command. Add `--quick` after `--auth` for three measured rounds.

```sh
CARGO_PROFILE_RELEASE_DEBUG=0 cargo run --locked --release --manifest-path ui/compare-gpui/Cargo.toml -- --auth
```

## Workload

A user opens a page of contracts, publishes one, loses permission, tries again, and regains permission. A team access change then affects 20 documents. The same sequence runs on the next page before project access is revoked. A full replay sums the elapsed time of those 15 operations in one run.

- A deterministic 10,000-document catalog supplies two 100-row pages. Only the current page is mounted. The 1024 × 3200 viewport fits all 500 action controls. The five operations are edit, share, publish, export and archive.
- Each page starts with permissions based on team, ownership and lock status. A team update delivers 100 decisions in one batch, including some unchanged permissions. A project revocation removes the whole list and shows a public fallback.
- Craft uses the real `Button`, `access`, `Decisions`, and `action(...).requires(...).run(...)` APIs. It processes updates in one effect and paints through `Harness::frame`. GPUI uses cached row entities with five local flags, styled clickable elements and guarded listeners. It notifies each affected row once per batch. Both use Inter.
- The harness checks the expected document and command, including zero calls for blocked clicks and no duplicate dispatch. It checks the enabled state of all 500 controls after each operation using Craft’s accessibility tree and GPUI’s rendered row state. These checks run outside the timers.

## Results

These measurements predate the migration of Craft’s action labels and fallback to typed messages. The current workload checks the rendered names against the same English labels used by GPUI.

Timings are in milliseconds for the first default run. Each framework ran one untimed warm-up and 60 measured replays, alternating order and opening a fresh window each time. The table reports nearest-rank percentiles. The last row uses the distribution of per-replay totals.

| Operation | Samples | Craft p50 | Craft p95 | GPUI p50 | GPUI p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Admit first page | 60 | 17.698 | 32.766 | 11.906 | 21.554 |
| Click Publish | 120 | 0.177 | 0.580 | 6.985 | 12.707 |
| Revoke one permission | 120 | 1.040 | 3.643 | 1.886 | 2.344 |
| Click denied Publish | 120 | 0.051 | 0.111 | 6.416 | 7.892 |
| Restore one permission | 120 | 0.994 | 1.829 | 1.883 | 2.334 |
| Revoke team access | 120 | 3.277 | 6.396 | 2.696 | 3.311 |
| Restore team access | 120 | 3.178 | 14.830 | 2.631 | 3.359 |
| Replace page | 60 | 19.837 | 115.307 | 9.137 | 10.652 |
| Revoke project access | 60 | 3.114 | 27.816 | 0.490 | 0.670 |
| Full replay | 60 | 59.500 | 174.316 | 68.271 | 91.231 |

The run used Linux x86-64 on an AMD EPYC 9V74 with a four-core CPU quota, Rust 1.100.1, release optimization and gpui-pre 0.3.12. The timings cover input or local policy delivery through CPU scene construction. They exclude catalog generation, initial window creation, validation, network requests, a remote authorization server, rasterization and presentation.

These figures compare two complete UI implementations. Craft includes the control kit, permission tickets and action registry. GPUI uses application-managed row state and core elements. The click timings include pointer movement, press, release and the resulting frame. They do not isolate authorization lookup cost. Real services must still authorize the mutation. [Integration and enforcement](ACCESS_CONTROL.md)

## Scene thread sensitivity

Craft had the lower median for the full replay in both default runs. The individual medians favor Craft for clicks and one-permission changes. GPUI handles page construction, page replacement, team changes and project removal faster. A project revocation measures removing 100 rows and 500 controls, including any scope cleanup.

The default Craft page replacement p95 was 115.3 and 114.2 ms across two runs. Setting `CRAFT_THREADS=1` for two diagnostic runs brought this down to 23.3 and 21.9 ms. The [scene worker configuration](../../scene/src/lib.rs) affects layout, shaping and related work. These runs isolate sensitivity to that setting. Determining the source of the stalls needs a trace. The framework default remains unchanged.

Each row below is a separate run of the full benchmark. Only Craft reads `CRAFT_THREADS`. GPUI ran with the same settings throughout.

| Craft scene setting | Craft p50 (ms) | Craft p95 (ms) | GPUI p50 (ms) | GPUI p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Default A | 59.500 | 174.316 | 68.271 | 91.231 |
| Default B | 57.525 | 296.866 | 67.926 | 87.938 |
| 1 thread A | 54.939 | 65.471 | 67.871 | 80.511 |
| 2 threads | 55.204 | 84.805 | 66.626 | 87.934 |
| 1 thread B | 55.174 | 64.598 | 66.826 | 78.961 |

[Per-operation summaries for all five runs, in microseconds](access-control-benchmark.csv)
