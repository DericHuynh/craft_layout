# Faster native hot reload for Craft

**Decision proposal for craft_planes, craft_scene and craft_ui**

The implementation now includes the [full-gallery measurements](GALLERY.md)
and a [Linux development workflow](../../../ui/HOT_RELOAD.md#small-rule-edits-on-linux).
This document records the original research and decision criteria.

Keep the dependency graph and the ordinary Rust API. First measure how much time we save by moving the test catalog and stable UI code out of the editable crate. Then use one small, independently compiled module for the gallery's Tasks rule, with explicit inputs, outputs and a versioned interface. Keep Subsecond as a trusted development baseline. Defer a custom native linker until traces of that smaller build justify one.

Two requirements drive this decision. A developer editing a computation should see the next correct frame quickly. The runtime also has to know when it can safely reuse existing state. We have evidence for smaller builds and more precise invalidation. Rust gives us no general way to call newly compiled code with an old, arbitrary closure.

## Where the time went

The previous Linux headless run used dx and Subsecond 0.7.10. It started the entire gallery, made four live edits in one process (rule, undo, rule plus handler, undo), exercised interactions and passed **1,467 of 1,467** cases after restoration. The initial build took 219.29 s. The ranges below cover those four observations.

| Measurement | Observed | Scope |
|---|---:|---|
| CLI hot patch | 38.09–43.73 s | Build through patch production |
| Driver interval | 43.01–48.66 s | Previous check to next verified change, including scheduling |
| Patched frame | 217–439 ms | Includes applying the patch and verification |
| Library on disk per edit | 341.83 MB | Full native gallery test build |
| Reconstructed table | ~695,000 entries, 14.54 MB JSON | Offline estimate from those binaries |

The baseline used `ui/gallery/hot_reload/test.py`. Its `stage` function deliberately placed the gallery, generated tests and localized strings in the final binary crate. The run used a memory-backed target directory with cleanup of intermediate bitcode after corresponding objects appeared. The timings describe that setup. A smaller app can behave differently.

The intervals overlap. The last undo gives the clearest breakdown. File timestamps put the last shared library write **35.495 s into a 38.645 s CLI interval**. About 92% of that interval had elapsed by then. That includes compilation and linking. It does **not** tell us the linker alone took 35 seconds. Only 23 of 256 cached application objects had fresh timestamps, representing 7.2 of 722.8 MB. This suggests substantial compiler reuse even though the final artifact was large. Timestamps cannot identify a safe minimal patch.

The isolated edit changed the count from 1 of 5 to 4 of 5. It needed four layout evaluations and five painted elements. Sibling list evaluations stayed at two and tag mounts at five. The mixed edit needed 173 evaluations and 781 painted elements. The edits differ, so use these counts to compare the scope of invalidation only. The main opportunity for save-to-frame latency is upstream. Reducing the frame pause remains worthwhile for responsiveness.

### What the tools actually do

* In dx 0.7.10 the [native linker][dxlink] collects the final crate's codegen objects, including reused objects, and can also include workspace libraries. The [jump table builder][dxpatch] joins old and new symbols by name. The [server][dxsocket] delivers the path and metadata. The library stays on disk. The offline table reconstruction used a different object parser version and did not capture the wire.
* [Subsecond][subsecond] maps the library, retains it, rebases the table and publishes it before running handlers. The [0.7.12][dx712] and [0.8.0-alpha.4][dx8] CLI sources examined also match native symbols by name. We did not benchmark those versions.
* In `reactive/planes/src/hot.rs`, `poll` passes a table to unsafe `apply_patch`. The registered handler then calls `sites::installed`. The source comparison in `hot/source.rs` and the live registrations in `hot/sites.rs` guide invalidation. A conservative refresh at that point cannot undo an incompatible native call. Loopback, process ID and build ID checks select a session. They establish no calling convention or layout guarantee.

## What Rust guarantees

An ABI is the agreement on how a caller passes arguments, returns a result and interprets memory. A library can have the expected symbol name while violating that agreement.

| Question | Documented guarantee or limitation | Consequence for Craft |
|---|---|---|
| Can we pass arbitrary Rust values between builds? | The [Rust ABI][abi] has no stability guarantee. [Type layout][layout] can change between compilations. A [wrong ABI call][ub] can be undefined behavior. | Pinning rustc and flags helps reproduction. It never proves compatibility after an edit. |
| Is `repr(C)` on the outer struct enough? | [Representation is not recursive][nested]. [Closure layout][closure] is unspecified. [Capture analysis][captures] depends on the body. | Specify the entire boundary, including field meaning, ownership, valid values and target. Keep `Vec`, `String`, references, trait objects and closures within their owner. |
| Can we identify a function by symbol or address? | [Rust v0 mangling][mangling] is not a stable ABI. [Function addresses][pointer] can merge or duplicate. [Vtable addresses][trait] are unreliable for identity. [TypeId][typeid] has unstable layout. | Use explicit logical IDs for rules. Use addresses only to dispatch within a validated generation. A [caller location][caller] is useful for diagnostics. |
| Can a suspended task resume in new code? | [Future layout][async] is unspecified. [Pin][pin] protects location and drop obligations. It supplies no migration mechanism. | Finish or cancel and drop with the original code available. Restart from explicit durable input. |
| Does exporting a symbol make a call safe? | [`no_mangle`][exports] imposes uniqueness obligations. [FFI unwinding][ffi] depends on the ABI and panic strategy. | Generate unique names, agree on a target C ABI and prohibit unwinding across it. An aborting panic may terminate the process. |

### Counterexample 1 — unchanged invocation, different captures

```rust
// Same argument types, closure site and set of captures.
move || price * 2 + fee   // old
move || fee * 2 + price   // new
```

With `price = 10` and `fee = 3`, the two normal binaries returned 23 and 16. Both closures were 16 bytes with alignment 8. The compiler's intermediate representation (MIR) showed the fields change from `[price, fee]` to `[fee, price]`. In the emitted LLVM IR only the two constructor insertions changed. The invocation still doubled slot zero and added slot one.

A patcher that preserves the old environment and replaces the invocation can silently preserve the old answer. Comparing field types, size, alignment, symbol and even invocation IR would miss the change. We ran the binaries independently and never passed incompatible data between them. Craft's `HotFn::current(run::<T, F>).call((f,))` passes the captured value as an argument. This avoids a pointer-size special case in Subsecond, but the argument still has the compiler's closure representation.

### Counterexample 2 — the source caller did not change

We changed only the multiplier in an upstream `engine::subtotal` from 3 to 4 and inspected the downstream consumer object with optimization enabled and LTO off.

| Upstream definition | Consumer object on this build |
|---|---|
| `#[inline(always)]` | No external reference remained. The caller changed from 4 to 8 bytes. |
| `#[inline(never)]`, concrete | An unresolved reference remained. The caller stayed byte-identical at 6 bytes. |
| `#[inline(never)]`, generic | The consumer emitted `subtotal::<u32>`. Its specialization changed from 4 to 8 bytes. |

[Inlining attributes][inline] are hints. [Generic instantiation][generics] can occur downstream. A relocation index cannot see a call that disappeared. A source-level list of changed functions cannot account for every generated instance.

Rustc already tracks [incremental query dependencies][inc], [monomorphized items and implicit uses][mono] and [codegen units][cgu]. This includes dependencies such as drop glue and vtables. Let rustc rebuild a complete, small module so it can account for inlining, constants, macros and generated code. Neither the [Cargo cache layout][cache] nor [rustc_interface][compiler] offers a stable per-function live-patch protocol. A compiler-integrated experiment would need a pinned toolchain and an explicit maintenance budget.

## Existing work worth adopting

| System | Mechanism | What to take into Craft |
|---|---|---|
| [Dioxus templates][dxtemplate], [React Fast Refresh][react], [Flutter][flutter] | Dioxus can diff RSX templates. React widens refresh based on module exports and importers. Flutter recompiles affected libraries while preserving live state. | Give declarative values a cheap path. Widen the scope when a boundary changes. Document which initializers will run again. |
| [Bevy change tracking][bevy] and [function systems][bevysys] | A persistent change resource lets infrequently run systems notice patches. | Keep a per-rule revision for sleeping windows. Planes already retains the latest edit per live site. Extend this to stable rule IDs. |
| [hot-lib-reloader][hotlib] and its [pre-reload blocker][hotblock] | Exports have restrictions. A caller can pause a reload to save state. | Keep the feature interface small and give the host an explicit checkpoint. |
| [abi_stable][abi-stable] and [WIT resources][wit] | The former checks module headers, versions and type layouts on load. The latter gives components explicit owned and borrowed handles. | Generate contracts and keep resources with their owner. A cached root module alone does not implement repeated activation. |
| [Mun][mun] and [Kitsune][kitsune] | Mun has runtime metadata for evolving fields. Kitsune uses explicit update points and state transformation. | Migrate a named application schema, never infer the meaning of two same-typed fields. |
| [Live++][live] and its [synchronization points][live2] | Splitting large build units and coordinating native patching tackle distinct costs. | Split the build first. Coordinate activation between frames. |
| [BEAM atomic load][beam] and [soft purge][purge], [JVM TI][jvm], [Linux livepatch][linux] | BEAM can refuse to purge busy code. JVM active frames retain old methods. Linux tracks transitions by task. | Separate preparing, activating and retiring code. Give each operation one generation. Rust has no equivalent VM tracking every live reference for us. |

[LLVM ORC][orc] provides resource trackers and [redirectable symbols][jitlink]. The [Wild incremental linking design][wild] explains reverse relocation indexes. Both are useful if measured time goes into relinking. Neither reconstructs erased compiler dependencies, validates Rust captures or decides when the last old task is done. Rust's [patchable function entry][laser] adds instruction space on supported targets. It does not supply those missing semantics either.

## Proposed architecture

### Four decisions with separate evidence

1. **Which code must be produced?** Cargo and rustc rebuild the edited module and its dependencies. Initially invalidate every exported rule in a rebuilt module. Narrow that set only with reliable producer evidence. A helper may affect multiple exports.
2. **Which values may cross?** A generated interface defines the call and ownership contract. The host checks the contract before dispatch. One key such as `gallery.tasks.count` identifies the operation. ABI revision, durable schema revision and build generation are separate fields.
3. **Which values must be recomputed?** Map each rule key to all live Planes slots using it. Mark those slots dirty, even when no signal changed. Ordinary reactive reads choose downstream work. Recollect dependencies even when a result compares equal. Keep unobserved computations lazy and remove disposed registrations.
4. **Which state can survive?** Keep models, inputs, strings, allocations and their destructors, graph handles, focus, windows, tasks, renderer and test catalog resident. Restore a documented snapshot on restart. Incompatible state needs an explicit migration or a fresh initialization.

### First candidate — a pure rule in a small library

In `ui/gallery/src/pages/tasks.rs` the current computation reads a vector of tasks in an ordinary derivation. Keep that derivation and its typed reads in the host. Give the editable module a plain Rust function over named, fixed-width inputs. A generated adapter can eventually hide the following [`cdylib`][dylib] export from the author. This is the standalone prototype in `contract/rule.rs`.

```rust
// SAFETY: this test library owns the only export with this name.
#[unsafe(no_mangle)]
pub extern "C" fn craft_tasks_count_v1(done: u64, present: u64) -> u32 {
    (done & present).count_ones()
}
```

Each bit represents one row in a block of 64. The host owns order, sets `present` for valid rows, calls the rule and sums the counts. Replacing the expression with `(!done & present).count_ones()` counts open tasks without counting padding. The host must keep the input order and meaning stable. Equal argument types cannot detect swapped arguments. Generate both sides from one named schema and test behavior against independent fixtures.

Limit the first experiment to pure synchronous computation with scalar inputs and outputs. Exclude retained pointers, callbacks, private worker threads, thread-local destructors and cross-boundary drops. The host keeps a typed handle to the module. Ordinary application builds can call the implementation directly. A procedural macro can generate adapters for explicitly declared functions. It cannot infer a safe persistence format for arbitrary closure captures. An already consumed `FnOnce` requires a replayable builder or restart.

Packing rows on every read could erase runtime gains. Benchmark packing separately against the existing iterator. If necessary, maintain bitsets with the host's row edits. A change to a rule's meaning still invalidates all affected aggregate results. Measure this cost on large lists before adding more machinery.

### Activation and failure policy

1. **Prepare off the UI thread.** Produce a uniquely named immutable artifact and manifest containing session, parent generation, target, interface and schema revisions, entry IDs, dependency identity and artifact digest. Reject stale parents, duplicates, missing exports, unsupported targets and incompatible schemas before dispatch. Keep the active generation on a compile or validation failure. A digest pairs the file with its manifest. Neither the digest nor a symbol lookup proves the function signature. The host must trust the generator and compiler that produced both adapters. Only use a trusted local producer. [Loading a native library can run initializers][libloading] before a query function is callable. A manifest is no sandbox.
2. **Publish once.** Resolve typed exports into an immutable table. At a coordinated boundary between outer flushes, finish active transactions and synchronize participating workers. Publish the table and its invalidations together. Each event, nested pull and frame retains one table. A sleeping window catches up before servicing its next read. Every dependent cache must observe the same revision. Never swap slots individually during a traversal.
3. **Drain old work.** Initially keep the library handle alive for every outstanding call and retain old mappings up to a bounded restart threshold. If asynchronous rules are introduced, tag completions with generation and request ID. Reject stale writes, and cancel or finish tasks with their original code available through drop. A timeout alone cannot establish quiescence. [`dlclose`][dlclose] offers no guarantee that memory is returned.
4. **Recover honestly.** Failed preparation leaves the previous version active. After publication, an external effect cannot generally be rolled back. Do not replay clicks or I/O. For unsupported edits restart the process and restore compatible host data. A native crash needs recovery outside that process.

| Edit | Fastest intended path |
|---|---|
| Color, length, translated value in an explicitly reloadable asset | Validate and publish data through existing signals. Compiled message definitions still need tooling or a build. |
| Pure task rule, private helper or constant inside the module | Rebuild that module and dirty its registered computations. |
| Tree shape inside a compatible, replayable builder | Remount its owned subtree. Preserve models above the owner. |
| Captures, host model layout, dependency outside the contract, unknown code provenance | Reject native reuse and restart with a compatible snapshot. |

## Feasibility measurement

On Linux x86-64 with rustc 1.100.1 and LLVM 23.1.5 we compiled the dependency-free rule as a separate Cargo library. We repeated the run in a second fresh target directory. Each run alternated the rule for 30 warm builds. Percentiles use nearest rank.

| Run | First build | Warm median | Warm p95 | Warm maximum |
|---|---:|---:|---:|---:|
| First | 147.304 ms | 73.095 ms | 166.695 ms | 369.211 ms |
| Repeat | 139.648 ms | 73.443 ms | 107.572 ms | 135.786 ms |

Each library was **412,408 bytes**. The build used incremental dev mode, debug info off, opt level 0 and 256 codegen units.

After each build the same C consumer ran in a fresh process. It checked 65,536 eight-bit mask pairs against a loop, high-bit cases and the gallery's five-row example. All 62 invocations across both runs passed. The timer covers the Cargo command only. Source writes, host data preparation, verification, live library loading, dispatch, invalidation and rendering are excluded. This tests a deliberately tiny module. See [the subsequent live gallery benchmark](GALLERY.md) for end-to-end measurements.

## Experiment that decides whether to replace Subsecond

Use the **entire gallery** for every live test. Keep the test inventory, starting state, toolchain, machine, profile and edit sequence fixed. Verify the same UI output and interactions in all variants.

1. Repeat the current dx baseline. Trace watcher delay, compiler phases, linker, symbol matching, transport, loading, publication, graph work, layout and first correct frame separately. Record artifact bytes, peak RSS and retained mappings.
2. Keep dx. Move the test runner and stable code outside the editable binary crate, keeping the Tasks edit in that crate. Have the resident shell accept the Tasks rule through a concrete function parameter in this variant, so the catalog has no dependency on the binary. Check the link inputs to confirm that workspace libraries and downstream generic instances did not pull the catalog back into the patch. This isolates the gain from splitting the build.
3. Switch only the Tasks rule to the small library. Compare a direct host call, packing plus direct call, and packing plus dispatch. Repeat paired edit/undo cycles, report sample counts, p50, p95 and worst pause, and measure memory through a reload storm. Try an [alternate codegen backend][backend] as its own controlled variable only if codegen dominates.
4. Compare each patched result with a fresh process on the same logical state. Include a no-op, a shared helper affecting two rules, changed subscriptions with equal output, removed slots, a sleeping second window, pending async work, a rejected ABI change, stale generations and bad builds. Check focus and draft survival, no duplicate external effects and no mixed-generation reads. Re-run all gallery cases after the sequence.

**Decision rule.** Keep dx if a crate split delivers comparable save-to-correct-frame time and acceptable pauses for the supported edits. Choose a narrow module loader if whole-program metadata and loading still dominate and the module passes the correctness and memory checks. Investigate compiler integration or an incremental linker only if phase traces show a remaining bottleneck there. A faster linker cannot make arbitrary Rust state transferable.

## Reproduction and evidence

Run from this directory on Linux x86-64 with an edition 2024 Rust toolchain, Cargo, a C compiler, GNU binutils, POSIX shell and Python 3. The probes use temporary directories and never patch a running application.

```sh
sh capture/check.sh
sh inline/check.sh
python3 -B contract/measure.py
```

The first two print compiler observations. Inspect the diffs and selected sections when changing toolchains. The emitted machine code and compiler output can vary by version. The last probe checks each build against the C oracle. Recorded outputs are in `observations/{capture,inline,compile,compile-repeat}.txt`. The prior gallery run and its separate object and table analyses are in `observations/{gallery,objects,maps}.txt`. See `ui/HOT_RELOAD.md` for the current development workflow.

[abi]: https://doc.rust-lang.org/reference/items/external-blocks.html#r-items.extern.abi.rust
[abi-stable]: https://docs.rs/abi_stable/0.11.3/abi_stable/library/trait.RootModule.html#method.load_from
[async]: https://doc.rust-lang.org/reference/expressions/block-expr.html#r-expr.block.async.layout-unspecified
[backend]: https://doc.rust-lang.org/cargo/reference/unstable.html#codegen-backend
[beam]: https://www.erlang.org/doc/apps/kernel/code.html#atomic_load/1
[bevy]: https://docs.rs/bevy_ecs/0.20.1/bevy_ecs/struct.HotPatchChanges.html
[bevysys]: https://docs.rs/bevy_ecs/0.20.1/src/bevy_ecs/system/function_system.rs.html#748-750
[cache]: https://doc.rust-lang.org/cargo/reference/build-cache.html
[caller]: https://doc.rust-lang.org/reference/attributes/codegen.html#the-track_caller-attribute
[captures]: https://doc.rust-lang.org/reference/types/closure.html#r-type.closure.capture.precedence
[cgu]: https://doc.rust-lang.org/nightly/nightly-rustc/rustc_monomorphize/partitioning/index.html#partitioning-codegen-units-for-incremental-compilation
[closure]: https://doc.rust-lang.org/reference/type-layout.html#closure-layout
[compiler]: https://rustc-dev-guide.rust-lang.org/rustc-driver/intro.html#rustc_interface
[dlclose]: https://pubs.opengroup.org/onlinepubs/9799919799/functions/dlclose.html
[dx712]: https://docs.rs/crate/dioxus-cli/0.7.12/source/src/build/patch.rs
[dx8]: https://docs.rs/crate/dioxus-cli/0.8.0-alpha.4/source/src/build/patch.rs
[dxlink]: https://docs.rs/crate/dioxus-cli/0.7.10/source/src/build/link.rs
[dxpatch]: https://docs.rs/crate/dioxus-cli/0.7.10/source/src/build/patch.rs
[dxsocket]: https://docs.rs/crate/dioxus-cli/0.7.10/source/src/serve/server.rs
[dxtemplate]: https://docs.rs/crate/dioxus-cli/0.7.10/source/src/serve/runner.rs
[dylib]: https://doc.rust-lang.org/reference/linkage.html#r-link.cdylib
[exports]: https://doc.rust-lang.org/reference/abi.html#r-abi.no_mangle.unsafe
[ffi]: https://doc.rust-lang.org/nomicon/ffi.html#ffi-and-unwinding
[flutter]: https://docs.flutter.dev/tools/hot-reload#how-it-works
[generics]: https://doc.rust-lang.org/cargo/reference/profiles.html#overrides-and-generics
[hotblock]: https://docs.rs/hot-lib-reloader/0.8.2/hot_lib_reloader/struct.LibReloadObserver.html#method.wait_for_about_to_reload
[hotlib]: https://docs.rs/hot-lib-reloader/0.8.2/hot_lib_reloader/#know-the-limitations
[inc]: https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html#incremental-compilation-and-the-compiler-backend
[inline]: https://doc.rust-lang.org/reference/attributes/codegen.html#the-inline-attribute
[jitlink]: https://llvm.org/doxygen/classllvm_1_1orc_1_1JITLinkRedirectableSymbolManager.html
[jvm]: https://docs.oracle.com/en/java/javase/24/docs/specs/jvmti.html#RedefineClasses
[kitsune]: https://www.cs.umd.edu/~mwh/papers/kitsune.pdf
[laser]: https://doc.rust-lang.org/unstable-book/compiler-flags/patchable-function-entry.html
[layout]: https://doc.rust-lang.org/reference/type-layout.html#r-layout.guarantees
[libloading]: https://docs.rs/libloading/0.9.1/libloading/struct.Library.html#safety
[linux]: https://docs.kernel.org/livepatch/livepatch.html#consistency-model
[live]: https://liveplusplus.tech/docs/documentation.html#unity_file_splitting
[live2]: https://liveplusplus.tech/docs/documentation.html#creating_synchronized_agent
[mangling]: https://doc.rust-lang.org/rustc/symbol-mangling/v0.html#v0-symbol-format
[mono]: https://doc.rust-lang.org/nightly/nightly-rustc/rustc_monomorphize/collector/index.html#mono-item-collection
[mun]: https://docs.mun-lang.org/ch04-04-hot-reloading#edit-struct-fields
[nested]: https://doc.rust-lang.org/reference/type-layout.html#r-layout.repr.inter-field
[orc]: https://llvm.org/docs/ORCv2.html#how-to-remove-code
[pin]: https://doc.rust-lang.org/std/pin/index.html#subtle-details-and-the-drop-guarantee
[pointer]: https://doc.rust-lang.org/std/ptr/fn.fn_addr_eq.html
[purge]: https://www.erlang.org/doc/apps/kernel/code.html#soft_purge/1
[react]: https://reactnative.dev/docs/fast-refresh#how-it-works
[subsecond]: https://docs.rs/subsecond/0.7.10/src/subsecond/lib.rs.html#486-546
[trait]: https://doc.rust-lang.org/std/ptr/fn.eq.html
[typeid]: https://doc.rust-lang.org/std/any/struct.TypeId.html#layout-1
[ub]: https://doc.rust-lang.org/reference/behavior-considered-undefined.html#r-undefined.call
[wild]: https://davidlattimore.github.io/posts/2024/11/19/designing-wilds-incremental-linking.html#relocation-reverse-index
[wit]: https://component-model.bytecodealliance.org/design/wit.html#resources
