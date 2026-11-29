# craft 0.2 baseline

These measurements were taken on 2026-11-25, before craft 0.2 removed the full and incremental solvers. They are the reference for the cold-solve target and for warm-solve regressions.

- `pangui_reference.tsv` lists mean solve times in nanoseconds for each PanGUI template: the dense full solver, the default solver after invalidation, a warm batch solve, and the first batch solve after the default-solver handoff. Pinned to one logical CPU, 21 samples.
- `pangui_paired.tsv` holds the raw paired samples against the 11 peer engines.
- `real_workloads_batch.tsv` and `real_workloads_incremental.tsv` hold 480-frame application runs pinned to one logical CPU. The `full_*` columns time a forced full solve; the `incremental_*` columns time the batch or incremental solver.

The golden layouts in [`tests/golden`](../../tests/golden) record the full solver's output for the fuzz corpora, the application workloads and the PanGUI templates.
