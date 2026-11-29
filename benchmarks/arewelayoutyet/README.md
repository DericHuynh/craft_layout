# arewelayoutyet benchmarks

The adapter uses the 13 PanGUI templates and parser from `arewelayoutyet` at `b1f5ff86eae840705950ae037f8d397e0f20a0a2`. It builds a dense `TreeAdapter`, adds a viewport root, and translates native Stack, Wrap, margins, padding, sizing modes, and constraints. The adapter writes absolute rectangles and uses the suite's viewport defaults. [Upstream benchmarks](https://github.com/DericHuynh/arewelayoutyet/tree/b1f5ff86eae840705950ae037f8d397e0f20a0a2/benchmarks)

## Compare two checkouts

```sh
python3 benchmarks/arewelayoutyet/compare.py --cpu 4 --pairs 15 \
  /path/to/arewelayoutyet /path/to/baseline-craft /path/to/candidate-craft
```

Use a CPU available on the host or omit `--cpu`. The probe compiles the same adapter twice in release mode with each checkout's default features. It excludes template parsing, tree construction, and geometry hashing from timing. The reported change is the median of paired warmed solve times. Process order alternates between pairs. The probe reports allocation counts and requested bytes for the first solve and the warmed batch, and checks the absolute edge hash across all runs. The measured node count excludes the viewport root.

## Use the upstream Criterion runner

The harness expects upstream's crate, so it names it `keru_layout` in its dependency, its feature, the adapter file it compiles (`src/keru_layout_helpers.rs`) and the adapter type (`KeruLayoutTree`, which `adapter.rs` provides as an alias of `CraftLayoutTree`). Cargo's `[patch]` matches packages by name, so it cannot substitute `craft_layout`. Instead, replace the harness's dependency with this checkout and point its `keru_layout` feature at it, as below. Copy `adapter.rs` over `benchmarks/src/keru_layout_helpers.rs` in the upstream checkout. Run the following command from that checkout's `benchmarks` directory with an absolute path to the local Craft checkout. [Adapter source](adapter.rs)

```sh
sed -i -e 's|^keru_layout = {.*|craft_layout = { path = "/path/to/craft_layout", optional = true }|' \
  -e 's|"dep:keru_layout"|"dep:craft_layout"|' Cargo.toml
cargo bench --bench pangui --features keru_layout -- keru_layout
```

The source adapter derives from the MIT-licensed upstream Keru adapter. [Upstream adapter](https://github.com/DericHuynh/arewelayoutyet/blob/b1f5ff86eae840705950ae037f8d397e0f20a0a2/benchmarks/src/keru_layout_helpers.rs) · [Upstream license](LICENSE)

## Compare Batch Pearce–Kelly with the upstream engines

Use a scratch checkout at the pinned arewelayoutyet revision. The paired runner keeps the upstream PanGUI templates, peer adapters, and adapter coverage. It adds two local timings: the dense `TreeAdapter`, which runs the full depth-first solve, and the owned `LayoutTree`, whose frames all run on the batch Pearce–Kelly scheduler, on identical inputs. Before each timed solve it invalidates the previous layout values. A warm batch solve reuses its dependency graph. Template parsing, tree construction, invalidation, and geometry checks happen outside the timer.

Each peer and workload pair gets 21 samples. The runner rotates the three modes (dense, batch, peer) and computes the mean time of individually timed solves per sample. The summary uses paired medians for ratios. Standard error reports the first batch solve, which captures and evaluates the dependency graph. `PANGUI_VERIFY_ONLY=1` checks exact absolute rectangle bits between the two Craft solvers on the first solve and after a retained solve. `PANGUI_FILTER` selects a template by name substring.

The reports linked here predate the removal of the owned full solver, when the first solve still ran that solver's pass before handing off to the batch scheduler. [First-solve runner](../first_solve/README.md) · [First-solve optimization and samples](../../reports/pangui-2026-11-24-first-pass-optimization/report.md) · [Earlier first-pass comparison](../../reports/pangui-2026-11-24-first-pass-parity/report.md) · [Default-first and handoff results](../../reports/pangui-2026-11-24-default-first/report.md)

Run these commands from the `craft_layout` checkout. Use a CPU available on the host or omit `taskset`. [Taffy 0.3 compatibility patch](../../reports/pangui-2026-11-23-optimized/taffy03-compat.patch) · [Peer timing boundaries](../../reports/pangui-2026-11-23-optimized/report.md#method)

```sh
craft_root="$PWD"
upstream_root=/path/to/arewelayoutyet-scratch
adapter_dir="$craft_root/benchmarks/arewelayoutyet"
bench_dir="$upstream_root/benchmarks"
cp "$bench_dir/benches/pangui.rs" "$bench_dir/benches/pangui_batch.rs"
git -C "$upstream_root" apply "$adapter_dir/batch-runner.patch"
git -C "$upstream_root" apply "$craft_root/reports/pangui-2026-11-23-optimized/taffy03-compat.patch"
cp "$adapter_dir/adapter.rs" "$bench_dir/src/keru_layout_helpers.rs"
cp "$adapter_dir/owned_adapter.rs" "$adapter_dir/batch_sampling.rs" "$bench_dir/benches/"
cat >> "$bench_dir/Cargo.toml" <<'TOML'

[[bench]]
name = "pangui_batch"
path = "benches/pangui_batch.rs"
harness = false
required-features = ["keru_layout"]
TOML
cd "$bench_dir"
sed -i -e "s|^keru_layout = {.*|craft_layout = { path = \"$craft_root\", optional = true }|" \
  -e 's|"dep:keru_layout"|"dep:craft_layout"|' Cargo.toml
BINDGEN_EXTRA_CLANG_ARGS="-idirafter $(gcc -print-file-name=include)" \
  taskset -c 4 cargo bench --bench pangui_batch \
  --features cephal,clay,backer,ply,yoga,taffy03,morphorm,torin,keru_layout,hooke,ui-layout \
  > paired.tsv
python3 "$adapter_dir/summarize_batch.py" paired.tsv
```

## Earlier dense adapter results

The paired PanGUI run with this adapter measured a **3.8190× minimum speedup** and a **5.4095× geometric mean** across all 13 workloads. The report includes the measurements against all 11 supported peers, allocation counts, and reproduction steps. [Original-adapter report](../../reports/pangui-2026-11-23-original-adapter/report.md)

## Optimization results

Across 19 alternating release pairs pinned to one logical CPU on an Intel Xeon Platinum 8573C host, the optimized crate reduced the equal-workload geometric mean of paired solve times by **9.98%** against the verified pre-optimization tree. All 13 workloads had lower median paired times. The reductions ranged from 3.7% to 26.9%. The absolute rectangle hashes matched throughout. Both builds made zero allocations in the initial and warmed solves of these templates. [Per-workload results](results.tsv)

### Supplemental workloads

| Workload | Observed change |
| --- | --- |
| 513-node chain of nested Fit containers | Warm solve went from 16 allocation calls and 40,800 requested bytes to zero |
| Depth-256 incremental reorders | Warm owned-tree edits went from 7 allocations to zero, and untracked adapter edits went from 14 to zero |
| Same-parent move at depth 256 | Median time for the edit went from 1,296 ns to 25 ns |
| Forward sparse grid with 8,000 tall spans | Median CPU time went from 467 ms to 1.48 ms |
| Start-aligned stacks with 1,024 leaves | Paired CPU time fell 19–27% across the measured axis, retained-output, and rounding cases |
| Single-context leaf churn | 32,768 insert and remove cycles went from 32,771 allocation calls to 3 |
| SVG with long escaped labels | Paired CPU time fell 42% with byte-identical output |

The reusable sizing and incremental worklists retain their peak backing capacity.
