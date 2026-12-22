# Craft reactivity

[craft_planes](planes/README.md) is the reactive engine. Its crate root
is `planes/Cargo.toml`. The [derive macros](macros/) resolve models
through `craft_planes` or the `craft_ui` re-export. [cargo-craft](check/)
adds help to Rust diagnostics. Each package builds with the repository
toolchain. The WASM benchmark scripts select their own toolchain.

## Verification

Run these commands from `reactive/planes` with Rust 1.100.1 and Verus
0.2026.12.20.7c69201. Set `VERUS` to the directory containing the Verus
binary and its bundled solver.

```sh
sh verus/check.sh
sh verus/check.sh --release
python3 verus/mutations.py
cargo test --locked --features oracle,diagnostics --lib --tests
cargo test --locked --features oracle,diagnostics --doc
```

The [shipped root](planes/verus/shipped.rs) imports production modules
directly. Ordinary Rust builds erase the ghost contracts. All roots run
with `--no-cheating`. Some roots include the same modules, so their
verification counts overlap.

| Claim | What Verus checks | What runtime tests cover |
|---|---|---|
| A hold publishes exactly when its connected component has finished | [Pair enumeration and grouping](planes/src/hold_groups.rs) check the overlap callback on valid indices and preserve every graph cut. [Connectivity](planes/verus/holds.rs) is equivalent to a finite walk in either direction. Unrelated work cannot block a component. | [Transitions](planes/tests/transitions.rs) construct real shared readers for all 64 graphs on four resources and all 24 answer orders. They check committed answers, latest answers and effect deliveries at every wake. The downstream traversal and set intersection are runtime code outside the theorem. |
| A partial refresh cannot discard unrelated pending work | [Packed operations](planes/src/effect_bits.rs) implement scalar and word invalidation, ordered callback traversal and queue restoration. [Delivery](planes/verus/delivery.rs) covers overlapping writes, retirement and interrupted snapshots given valid queue membership. | [Interrupted delivery](planes/tests/delivery_retry.rs) exercises actual unwinding through callbacks and round-limit cleanup. Rust destructor execution and arbitrary user code remain outside the proof. |
| Sparse sums match fresh evaluation | [Map folds](planes/verus/map_folds.rs) use the [production queue](planes/src/map_fold_pending.rs). Valid edits induce coverage, including repeated hits and notifications during a drain. The bounded integer theorem assumes stable resolved values and notifications for changed subscribers. | [Boundary cases](planes/tests/map_fold_pending.rs) exercise independent readers, removals and word boundaries. [Differential tests](planes/tests/differential.rs) compare the running graph with independent full evaluation on generated programs. |

[Mutation checks](planes/verus/mutations.py) first verify the unmodified
roots. In temporary copies they merge independent holds, omit the first
resource's overlaps, overwrite a pending word, and erase new notifications
during a drain. Each mutation must produce a proof failure in the changed
module. A compiler error or timeout fails the check.

The [families design](FAMILIES.md), [pipeline notes](PIPELINES.md) and
[design log](DESIGN_LOG.md) record earlier designs and measurements.

## Automatic reload

On Linux, enable [automatic view edits](../ui/HOT_RELOAD.md#automatic-edits-in-ordinary-views).
Run the two Verus checks above, then use these commands in `reactive/planes`.

```sh
cargo test --locked --features auto-reload --lib --test automatic
python3 verus/mutations.py --runtime
```

The verification roots use `#[path]` to include the same Rust modules
compiled by Cargo. The executable bodies are shared. Specifications and
loop invariants are enabled only under Verus.

| Production code | Directly checked property | Boundary |
|---|---|---|
| [Site writer and comparison](planes/src/hot/automatic/compatibility.rs) | The [compatibility proof](planes/verus/hot_compatibility.rs) shows that comparing the residual bytes and site streams accepts precisely equal inputs. Ordered records preserve every name byte, ordinal and kind. | The compiler and reader must classify syntax and supply records in the same order. |
| [Store and graph transition](planes/src/hot/automatic/epoch.rs) | [Publication](planes/verus/hot_epoch.rs) keeps the exact previous payload on failure, rejects stale bases, prevents wraparound and installs the submitted value on success. Graphs defer adoption inside transactions, builds, flushes and running computations. | The history theorem assumes lock serialization, immutable tables and correct busy flags. It does not model the mutex or atomic ordering. |
| [Routing](planes/src/hot/automatic/routing.rs) and [adoption](planes/src/hot/automatic/adoption.rs) | [The graph proof](planes/verus/hot_routing.rs) checks the table move and ordered list of live slot IDs together. A malformed route or stale head changes neither field. Even an empty valid route installs the new table. | Map lookup, scope cleanup and change detection are tested. Downstream equivalence to full recomputation assumes stable site identity, a sound change mask and deterministic rules over the recorded dependencies. |
| [Checked arithmetic and polarity](planes/src/hot/automatic/formula.rs) | [Formula checks](planes/verus/hot_formula.rs) compare both operand orders with unbounded arithmetic including intermediate overflow. Applying the predicate to each row gives the fresh count. | The host supplies the operand values. The Rust test checks that overflow skips the other read. |
| [Builder suffix extraction](macros/src/auto_suffix.rs) | [The structural proof](planes/verus/hot_suffix.rs) verifies the actual loop preserving the opaque prefix, literal order and cumulative budget. It cannot accept a truncated tail. | The classifier must be deterministic. The proof concerns the child sequence. Rendering, focus, identity, and accessibility are exercised by the UI and gallery tests. |

The [live source test](planes/tests/automatic.rs) uses real files, two
instances, transactions, disposal, undo and invalid cross-file edits.
The mutation runner verifies the baseline first, then changes the shared
implementation in temporary copies. With `--runtime`, eight reachable
defects must fail **both** verification and an assertion in the live
watcher test. Compiler errors, skipped tests and timeouts fail the check.
