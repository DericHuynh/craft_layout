# Design log

What implementing `ComptuationEngineDesignDoc.md` §1.1 confirmed, refuted or changed. Each entry names the test that holds it.

## Confirmed

| Theory | Test |
| --- | --- |
| Lazy derived cells make native mutable indexing sound: `cx[h] += 1` marks before handing out `&mut`, and reads refresh | `tests/core.rs`: `reads_writes_and_derives`, `in_place_mutation_of_non_clone_values` |
| Ten writes then a read cost one recompute; unread cells cost nothing | `derives_are_lazy_and_run_once_per_change` |
| Equal results stop propagation | `equal_results_stop_propagation` |
| Conditional dependencies switch | `conditional_dependencies_switch` |
| Diamonds are glitch-free and delivered once per transaction | `diamond_is_glitch_free_and_delivered_once` |
| Sinks that write with `set` settle; sinks that write each other in place hit the round limit and are reported | `sinks_write_*`, `sinks_writing_each_other_in_place_*` |
| A read that closes a cycle panics, by whichever route the handle arrived | `a_cycle_panics`; `tests/probe_cycles.rs` |
| Closures that capture only handles need no `move`, including handles in a struct of handles | `closures_that_capture_only_handles_need_no_move` |
| The engine agrees with a from-scratch interpreter on 200 random graphs with conditional reads | `matches_a_from_scratch_reference` |
| A collection reader of one key re-runs only for that key; one of an absent key, on insert or removal; `len` and `keys` ignore value changes | `tests/keyed.rs`: `a_reader_of_one_key_*`, `a_reader_of_an_absent_key_*`, `structure_readers_*` |
| A family creates a key's cell on first read, also inside rules, and re-runs only that key | `a_family_creates_a_cell_per_key_on_first_read` |
| A fold costs one `map` call per changed entry, and an equal total stops propagation | `a_fold_counts_without_rescanning`, `a_fold_over_existing_entries_and_its_cutoff` |
| Collections, folds and families agree with a from-scratch model over random edits | `tests/keyed.rs`: `matches_a_from_scratch_reference` |
| Verified code has no cycles: ghost ranks decrease along every read; same-rank reads, handles from cells and unchecked tree recursion are rejected | `verus/check.sh` |
| A model field reader re-runs only for its field; whole-value writes reach every field; an effect can watch one field | `tests/aspects.rs` |
| A projection re-runs only the readers of keys whose value changed: a selection change re-runs 2 of 10 rows, a grouping only the changed group; it agrees with a from-scratch grouping when groups are read at random; a fold over it stays incremental | `a_projection_*`, `a_fold_over_a_projection` |
| A reader of an absent key re-runs only when that key arrives | `a_reader_of_an_absent_key_*`, `a_projection_is_a_selection` |
| A rule that panics keeps its value and runs again on the next read | `a_rule_that_panics_keeps_its_value_and_runs_again` |
| Disposed effects never run, including one that disposes itself; family members nobody reads are collected after the transaction, recreated on demand, and their node ids reused (5,000 changes, flat node count) | `tests/lifecycle.rs` |
| An `App` keeps its graph across events, and its handles cannot leave `setup` | `an_app_handles_events_across_transactions`; `compile_fail` doctest on `App` |
| A task delivers in its own transaction from `poll`, and cancelling drops its future; a stream and a resource are compositions of `task` and `effect` | `a_task_*`, `a_stream_is_a_task_that_starts_the_next`, `a_resource_is_an_effect_that_restarts_a_task` |
| Effects that write each other with `set` settle (`bind`) | `sinks_write_and_their_writes_form_the_next_round` |
| Steady-state writes and reads allocate nothing (1,000 transactions; 1,000 entry writes with a fold and a key reader) | `tests/alloc.rs` |
| A write keeps "a node that is not clean has no clean subscriber", and marks every reader of the written aspects dirty | `verus/scheduler.rs` (`--no-cheating`) |
| Writes through any alias are blocked by a live read; derived cells can neither write, create, nor be written; handles cannot escape the root | `compile_fail` doctests in `src/lib.rs` |

## Changed by a counterexample

1. **Rules could borrow only `'static` data.** `root` takes `for<'s> FnOnce(&mut Cx<'s>)`, so `'s` may be any lifetime, and a rule capturing a local declared outside `root` failed with E0597 ("borrowed for `'static`"). Fix: a second lifetime as in `std::thread::scope`: `Cx<'s, 'env: 's>`, so rules may borrow anything that outlives the call. Test: `rules_borrow_the_environment`.

2. **`'env` broke cross-root branding.** With `'env`, the inner root may choose its `'env` to be the outer root's `'s`. A reference can be shortened, so `b[x]` compiled for a handle `x` of root `a`. That is unsound: root `b` could hand out `&mut` to a value root `a` has borrowed. Fix: the cell types carry the invariant brand, `&'s Input<'s, T>`; "outlives" cannot make two invariant lifetimes equal. The `compile_fail` doctest now fails for that reason (rustc: "`Input<'s, T>` is invariant over the parameter `'s`"). Handles remain plain references, so entry 1 of "Confirmed" still holds.

3. **A `Sink` trait broke closure inference.** rustc infers a closure's argument types only from an `Fn`-family bound. With `output(sources, impl Sink)`, closures needed `|cx: &mut Cx|`, and that annotation made them generic over every context lifetime, so their handles had to be `'static`. Fix: `output` takes `impl FnMut(&mut Cx)`; a host sink wraps itself in a closure.

4. **`observe(h, |cx, value, previous|)` (revision 2) cannot be built for inputs written in place.** An in-place write keeps no old value, so `previous` would need `T: Clone` and a copy on every write. Handing out `&T` together with `&mut Cx` also means moving the value out of the cell, after which `cx[h]` inside the callback could not read it. Outputs therefore receive only `&mut Cx`, and read what they need.

5. **A cyclic read that returned the previous value was a use-after-free.** The safety argument assumed a reference to a computing cell's value ends inside that cell's run. But a rule can reach a suspended outer rule's context: `high` lends a callback that captures its own `cx` through a higher-kinded scoped thread-local (sound on its own, as in the `scoped-tls-hkt` crate), then reads `low`; `low`'s rule calls the callback, which reads `low` through `high`'s context and keeps the reference in `high`'s frame. `low` then writes its new value and frees the old string while `high` still holds it. Miri reported the UB. Fix: a cyclic read panics instead of handing out a reference. Test: `through_a_suspended_rules_context`.

6. **A family rule could not read its own family.** The rule is written before the family exists, so it cannot capture the handle. An attribute over a structure, such as a node's depth from its parent's or a folder's size from its children's, needs exactly that. Fix: `recursive_family(|cx, this, key| ..)` passes the family to its rule; `family` is `recursive_family` ignoring it. A key that reaches itself panics as a cycle. Tests: `a_recursive_family_*`.

7. **Static ranks cannot cover run-time depth; ghost ranks can.** Type-level ranks (`Zero`/`Next<N>`) reject every smuggling route, but a tree of run-time depth needs one more `Next` per level, and rustc stops at the recursion limit. Ranks therefore live in Verus specs (`verus/spec.rs`), where a family's rank is a function of its key: `tree.rs` proves depths acyclic by reading a parent only when its key is lower. Unverified code keeps the run-time cycle panic.

8. **Freeing a family member inside its own method was UB.** `dispose(&self)` freed the member, `self` included, while `&self` was a protected argument. Miri flagged it (Stacked Borrows). Fix: `dispose` unlinks and returns the allocations; the caller frees them after the call.

9. **A dirty group cell skipped the index's pending changes.** A group's cell computes nothing itself; it reports whether the index's last apply touched it. When it was already dirty it skipped the check phase, never refreshed the index, and reported "unchanged". Every-step reads in the random test hid it; reading one random group per step exposed it (and fails with the fix reverted). Fix: the group cell refreshes the index first, as a rule refreshes what it reads. (The index is gone, entry 13; projection key cells keep the fix.)

10. **`is` readers were outside the subscriber lists, so marking missed them.** A comparison against a derived cell was never marked when the cell's sources changed, and a "check" refresh never looked at what was compared. Fix: marking walks `is` readers too, and a check refresh visits them after the sources. (`is` is gone, entry 13.)

11. **Re-running one reader of a widely read cell cost that cell's whole subscriber list.** Each run dropped its subscriptions and re-added them: 10,000 readers of one input cost 3.8 µs each. Fix: a run keeps its previous sources and diffs them at the end; the aspects of an edge live with the reader; a per-run stamp makes repeated reads O(1). Now 37 ns (`examples/bench.rs`).

12. **An index group's flag pointer was a shared reference into the group, then invalidated.** The graph held `&group.flag` as the group cell's function, and applying changes took `&mut` over the whole group to edit its members, which Miri (Stacked Borrows) reports as UB on the next refresh. Fix: raw field pointers (`addr_of!`), and only the members are borrowed mutably. (The index is gone, entry 13; projection flags are raw allocations.)

13. **The API had grown to about 25 entry points; it is now 8** (input, derive, effect, keyed, project, family, fold, task), plus `root`/`App` and `model!`. From Solid 2.0 (`@solidjs/signals`): split effects, `effect(compute, apply)`, replace outputs, their `Sources` tuples, `bind` and `for_each_key`; projections (derived collections reconciled by key, Solid's `createProjection`) replace the index, `is` (Solid dropped `createSelector` for the same reason) and derived-list rendering; one `task` replaces `run`, `repeat` and `resource`, which are now compositions with tests. Removed outright: `derive_with` and field projections of derived cells, `version`, `Fresh`, `ReadOnly`. Not taken from Solid: writes batched to a microtask. Here a write is visible to the next read and cells refresh on read, which is simpler in a synchronous engine and keeps `cx[h] += 1` meaningful.

14. **Generic collection parameters brought `move` back.** `get(collection: impl Collection)` takes the handle by value, so closures captured the variable, not the reference (E0373). Fix: `collection: &'s C`, like the single `Index` impl.

15. **A reader of an absent key re-ran on every insertion.** Absent-key readers tracked the whole key set, so a selection re-ran every unselected row. Fix: an absent key read gets its own cell, which the key's slot adopts when it arrives.

16. **Dropping deliveries at the round limit left effect cells dirty under clean outputs.** That breaks "not clean implies subscribers not clean": later writes stopped at the dirty cell and the effect never ran again. Fix: dropped deliveries bring their sources up to date first. Test: `sinks_writing_each_other_in_place_hit_the_round_limit` (the loop now starts at creation, since effects apply once immediately).

17. **A projection's flags were written through its pointer after it was shared** (Miri, Stacked Borrows). Fix: the collection-wide flags are made before the projection is allocated. Test: `a_fold_over_a_projection` under Miri.

18. **Projections became incremental, and fold, projection and grouping one primitive: the collection attribute** (`ComptuationEngineDesignDoc.md` §1.2). Each source entry contributes `(key, value)` pairs, and the output holds, per key, the sum of its contributions in an abelian group (`()`, numbers, tuples, `Bag<T>` Z-sets), present while its count is not zero. Summing is linear, so one entry's change costs its own contributions. Test: `a_collect_reruns_one_entry_per_change`, where regrouping one of 1,000 entries runs one rule and two group readers. A collector is not marked through: that would mark every output key. Instead a write that reaches one of its parts queues it and notes the part, and it runs at the next read or the end of the transaction, writing only the keys whose sums changed. Parts are tracked cells, so a rule may read other cells (`a_collect_rule_reads_other_cells`), and collects compose (`collects_compose`). `project` is one part; `fold` is a collect into `()`.

19. **Swapping applied and latest contributions left stale lists.** After applying a part, its latest contributions are swapped into `applied`; a note left by the part's own change then compared the stale list and retracted everything. Fix: a part is applied only when its version moved since the collector last saw it.

20. **A part's change re-queued its running collector**, which the next read's `settle_all` took for a cycle. Fix: `settle_all` skips a running collector (its notes wait for the next run); only a read of a collector's own output while it runs is a cycle.

21. **Parts start plain.** A part's rule first runs inside the collector, untracked, with the collector reading the entry's node itself. A read counter in the graph tells whether the rule read anything else; if it did, the part becomes a tracked cell. Most rules read only their entry and cost no cell. A fold's sum is a cell the collector writes when the total changes, not a derive over the collect, and collectors are told only of new keys, not of every value write. Row mutation through a fold went from 248 to 114 ns (was 71 before folds became collects); regrouping one of 10,000 entries and reading a group costs 227 ns (`examples/bench.rs`).

22. **A rule cannot return an iterator that borrows its entry.** `collect(src, |_, &id, t| t.tags.iter().map(..))` fails: a closure's return type cannot depend on its argument's lifetime when the bound names one return type, and a helper trait with an `Fn` supertrait does not help closure inference on stable (probe: "higher-ranked lifetime error"). (Superseded by entry 25: rules now write to an `Emit`.) Reading back works with standard iterators: `cx.keys(open).filter_map(|id| cx.get(tasks, id))`, `cx.get(by_tag, &t).into_iter().flatten()`, `cx.iter(totals).max_by_key(..)`; `Bag` implements `IntoIterator` (for `&Bag`), `FromIterator` and `Extend`, without allocating to iterate. Tests: `tests/iterators.rs`.

23. **The collector held `&mut` to a part's lists across the part's own run** (Miri, Stacked Borrows): refreshing a tracked part re-borrows its lists. Fix: the collector borrows them only after the refresh. Test: `a_collect_rule_reads_other_cells` under Miri.

24. **The crate builds on nightly with Polonius** (`rust-toolchain.toml` pins `nightly-2026-08-29`; `.cargo/config.toml` passes `-Zpolonius=next`; the main workspace stays on stable). What it buys: returning a borrow on one path and writing on the other ("NLL problem case #3"), e.g. a get-or-insert over `&mut Cx` (`tests/polonius.rs`; stable 1.99 and 1.100 reject it with E0499). What it does not: a rule still cannot return an iterator borrowing its entry (entry 22). That is closure signature inference, not borrow checking, and `unboxed_closures` does not help either: a closure's return type is inferred once and cannot depend on a higher-ranked argument lifetime. Every `compile_fail` soundness test still fails under Polonius, for its original reason (lifetime escape, E0502, E0596, E0594, E0521). The engine's own code does not rely on Polonius, so `verus/check.sh` still builds it with the Verus toolchain.

25. **Rules write their contributions instead of returning them; `.collect::<Vec<_>>()` is gone.** A rule receives `out: &mut Emit`, which reads like `Cx` (through `Deref`: `out[threshold]`, `out.get(..)`) and takes contributions with `push` or `Extend`, so `out.extend(t.tags.iter().map(|&tag| (tag, Bag::one(id))))` borrows the entry freely and allocates nothing. Ruled out first: returning `impl Trait` from a closure, even on nightly with `closure_lifetime_binder` (E0562 "`impl Trait` is not allowed in closure return types"); `unboxed_closures` bounds with an unnamed return (entry 24); and `Box<dyn Iterator + 'a>` as the return type, which infers but allocates per run. Closures still need no annotations or `move` (`tests/iterators.rs`, `tests/keyed.rs`).

26. **Optimization pass, measured with callgrind** (`examples/profile.rs`, one workload per run: `valgrind --tool=callgrind target/release/examples/profile <workload>`). Instructions per operation, before → after:

    | Workload | Before | After |
    | --- | --- | --- |
    | write an input, read a derive (`derive`) | 582 | 525 |
    | chain of 100, per node (`chain`) | 549 | 468 |
    | transaction through an effect (`effect`) | 1,482 | 1,312 |
    | row update through a fold (`fold`) | 1,331 | 1,119 |
    | regroup one of 10,000 entries (`group`) | 2,927 | 2,549 |
    | keyed insert (`insert`) | 1,298 | 1,243 |

    What did it: (a) a run keeps its source list in place and only advances a cursor while reads repeat in order, falling back to the diff only when they diverge (no swap, pool or diff per run); (b) a read of a cell that needs no refresh takes one borrow; (c) a write to a node nobody reads only bumps its version; (d) a part whose new contributions have the same keys adjusts each sum in place (one lookup, not retract and add); (e) `Bag` has a one-element form that does not allocate, and its updates search the map once. `#[inline]` hints and one codegen unit changed nothing measurable. Wall clock (`examples/bench.rs`): write+derive 36 → 30 ns, fold row 115 → 103 ns, regroup 220 → 192 ns, effect diamond 169 → 147 ns. What remains is spread over RefCell borrows, bounds checks and per-run bookkeeping (about 450 instructions per link); the next step would be dropping the graph's `RefCell` for unchecked access, which trades a safety net for ~5%.

27. **Reverted to the model before collection attributes (entries 18–23, 25), keeping everything else.** Removed: `collect`, `Bag`, the `Group`-valued projections, the collector queue outside lazy marking, plain and tracked parts, and the read counter. Restored: `project` with any `PartialEq` value, reconciled by key through flag cells that read the projection's driver, and the dedicated incremental `fold`. Kept: the core optimizations of entry 26 (cursor tracking, one-borrow reads, unread writes), Polonius, `&'s C` collection parameters, absent-key cells, standard-iterator reads, and the fixes. New: a projection's rule takes a sink, `project(|cx, out| out.extend(cx.iter(tasks).filter(..)))`, separate from `cx`, so it can extend with an iterator over `cx` without `.collect()` (a sink that also derefs to `cx` could not: the iterator would borrow it while `extend` needs it mutably). Cost: a projection re-runs its rule in full, O(entries): regrouping one of 10,000 entries costs 15 µs, against 0.19 µs with collection attributes. The fold is back on its dedicated path: 60 ns per row update (103 ns as a collect; 71 ns before the core optimizations). Filters keep their values (`tests/iterators.rs`).

28. **Incremental projections, after Solid 2.0.** Solid 2.0 has no incremental grouping. It splits derived collections into `mapArray` (per item: only a changed item's mapping re-runs) and `createProjection` (the rule mutates a draft of its previous output, so it costs what its edits cost). The engine now has both. `filter_map(source, |cx, k, v| Option<W>)` gives each source entry its own cell, whose map may read other cells. `project(|cx, out| ..)` takes a `Draft`: `insert`/`remove`/`get_mut`/`clear` edit in place, and `reconcile(pairs)` replaces the output, diffed by key. Two mechanisms keep `filter_map` O(changed entries). (a) Queues: a node carries an `owner` (free, in `Node`'s padding). When a `filter_map` entry leaves the clean state, `Graph::raise` queues it with its projection and dirties the driver, which re-runs only queued entries. The entries are not the driver's sources, so it never checks them all. (b) Output nodes: an output key's node is its entry cell, not a flag reading the driver, so a write marks only that key's readers. With flags, every write marked all 10,000 flags "check": 79 µs per change. If a `map` panics, an unwind guard puts the entries not yet run back on the queue, because an entry is queued only on leaving the clean state. Wall clock: regrouping one of 10,000 entries plus reading the group costs 131 ns as `filter_map` + `fold`, against 14.8 µs as a full-re-run `project`. One entry change plus a key read costs 70 ns. The Verus wrapper has `filter_map` at a chosen rank (`verus/todo.rs`, `open_tasks`).

29. **More from Solid 2.0: writable derives, cleanups, resources.** The README of `@solidjs/signals` 0.13.13 was checked against the engine. Three items were copied:
    - **`writable(f)`**: Solid's writable memo, a `repr(transparent)` `Derived` that implements `Write`. Writing one first refreshes it, so a source change from before the write is taken in and the write holds. Inputs skip that refresh through a `Write::DERIVED` constant (write+derive stays at 31 ns). Counterexample: an effect writing an input leaves readers a round stale.
    - **`on_cleanup`**: Solid's `onCleanup`. A cleanup is registered with `&mut Cx` (closure parameters infer, which a returned cleanup's would not) and attached to the effect whose `apply` is running, or to the root. It runs newest first before the next `apply`, on `dispose`, and at teardown (`root`'s end, `App` drop). It does not run on unwind; the closures are then only dropped. With no owner tree, an inner effect is disposed by a cleanup.
    - **`resource(source, fetch)`, `is_pending`, `reload`**: Solid's async memo, held value and `isPending`, as a composition of a derive (so an equal source does not refetch), an effect, a task and `on_cleanup` (cancel the previous future, so a stale output never lands).

    A fix came with it: `Task` carries its slot's generation. Before, cancelling a finished task could cancel an unrelated task that reused its slot, and resources cancel finished tasks routinely.

    Not copied: microtask batching (synchronous lazy reads fit Rust better), transitions across several async sources, error and loading boundaries (`Result` values), context and the owner tree, `snapshot`/`merge`/`omit`/`deep`/`storePath` (JS proxy concerns), `repeat` (a family by index), render-phase effects (craft_ui's frame loop), and custom `equals`.

30. **Transitions over several async sources, and boundaries.**
    - **Pending bit:** each node has one (in padding), and a run is pending if anything it read was. Pending is set as soon as a resource's source changes: the resource node compares the current key and reload count with those of its last output, so there is no round in which a reader sees the source change but not the pending. A flip of the bit counts as a change even when the value is equal, so readers learn it. `filter_map` drivers count their pending entries, so `iter`, `len` and folds over the output are pending too.
    - **Effects hold** while their `compute` is pending. That is Solid's transition, entangled per effect: an effect reading two resources driven by one input applies once, when both have loaded. A resource whose source is pending does not fetch, so a dependent fetch never runs with a stale or placeholder key.
    - **`loading(content, fallback)`:** absorbs pending (it takes the run's pending bit). It shows the fallback until the content is first final, then the last final content during reloads.
    - **`catch(content, fallback)`:** an error boundary with errors as `Result` values propagated by `?`. The crate is `no_std`, and wasm aborts on panic, so panics are not caught. `reset(h)` walks `h`'s sources and reloads every resource found, as Solid's reset re-runs a boundary's content.

    Cost: about 2.5–3% more instructions per derive run, chain link and effect transaction (derive 535 → 548, chain 498 → 513, effect 1373 → 1409, callgrind). That is after moving the pending store into `run_tracked`'s existing node access and storing to the run only when a source is pending. `is_pending` replaces the resource-only version and takes any handle.

31. **Global transitions, by copy-on-write.** Before, holding was per effect; now every read outside rules holds. When a pending run is about to overwrite a value whose last run was final, the old value moves to `Graph::held`, a side table keyed by node with a type-erased box. Reads outside rules (`computing` is `None`) look there first when the table is not empty.
    - **Collections hold per key**, as the key's `Option<V>`. A `filter_map` entry is keyed by its entry node. A `project` key is keyed by its flag node, with the run's list released when the rule is final. So values, removals and new keys stay at the last final state.
    - **Release:** a node's held value is released when it becomes final (in `refresh`), when it is written directly (a `Writable`), when its node is freed (a collected family member, whose id would otherwise be reused with another type), and when the context drops.
    - **What is not held:** a cell that was never final holds nothing and shows its current value. `Draft::get_mut` was removed, since holding the old value would need `Clone`.
    - **Soundness:** this is S4 again. A held value is dropped only when its node runs or is written, which needs the node not clean or `&mut Cx`, and a reference to it is handed out only while the node is clean.
    - **Cost:** about 2–4% more instructions on top of entry 30 (derive 548 → 568, chain 513 → 530, effect 1409 → 1426 per op). Writes take one borrow to check whether the run is pending, with the hold path `#[cold]`.

32. **Solid 2.0's async semantics, rule by rule.** Ported from Solid's rule files (`packages/signals/docs/RULES-FUNDAMENTALS.md`, `RULES-DERIVED.md`, `SCENARIOS.md`) and RFC 05. Its test files were not reachable. `tests/async_spec.rs` has one test per rule.
    - **Changed from entries 30–31:**
      - A first load is *loading*, not pending (F-9): outside reads see `None` and `is_pending` is false.
      - `reload` is quiet, like Solid's `refresh`: not pending, nothing held.
      - The loading boundary catches only loading, and is disarmed after its first content (F-5).
      - Inputs whose writes asked a new question are held with it, so memos that read only them are held too (F-2, S-25).
      - Holds are groups (union-find) that merge when one run reads two, or when one written input asks two questions (D-9, D-33). They commit when no fetch in them is in flight, at the end of the flush, so a fetch that a landing starts joins first.
      - A question whose source is still in flight waits (bit `WAITING`) and then joins its source's hold (D-9). Resource fetchers are delivered before other effects, so holds are in place before user effects look.
      - `latest(h)` is new (D-22).
    - **Mechanism:**
      - Each node has three transition bits (`PENDING`, `LOADING`, `WAITING`) and a `has_final` flag, all in padding; nodes stay 104 B.
      - A resource keeps `committed` (what outside reads see) and `staged` (an answer landed in an open hold: what rules and `latest` see). Answers are filed at delivery, under `&mut Cx`, and a staged answer whose hold committed is promoted first.
      - Copy-on-write now keys on `has_final`, not on the previous run being final. A hold's first pending run may write nothing (an equal value), and the later overwrite must still keep the copy.
    - **Deviations, pinned by tests:**
      - Writes are visible within their own tick (no F-10 batching), and a reader evaluated inside the tick keeps what it computed there.
      - A plain read of a held input shows the written value (no old copy without `Clone`).
      - A cell first evaluated during a hold shows the transition's value. Solid evaluates it against committed state; here, on-screen cells are always evaluated, so they are held correctly.
    - **Cost:** the derive microbenchmark is 612 instructions per op against 535 before any transition support (entries 30–32 together).

33. **Fifth simulated project (design doc, Appendix F).** A mail client in `tests/sim_mail.rs` runs a scripted session against a fake server and a screen log.
    - **Bugs found and fixed:** two, both about probes. `is_pending` held its own reader, so a spinner never showed. `latest` joined the hold instead of escaping it, so nothing could render ahead of a selection's fetch. Both now use `Graph::track_quiet`, which subscribes without taking on the read cell's transition state. Each has a spec test.
    - **Deviation noted:** a probe notifies on any change of its cell, not only of its verdict; put a `derive` in front.
    - **Open:** a keyed fold (unread counts per folder re-scan today), an optimistic overlay (written by hand today), and carrying a resource's `Err` into `catch` with `?`.

34. **Proofs of the highest-value properties (Verus, `--no-cheating`, in `verus/check.sh`).**
    - **Glitch-freedom (`verus/consistency.rs`, 28 items; superseded by entry 35).** This models `Graph::write`, `Cx::refresh` (check-marked cells refresh their sources and are clean without running if none changed; dirty cells run) and `Graph::changed`, over an acyclic graph whose derived cells apply arbitrary pure rules (a `Rules` trait).
      - Invariant: *closed* (a cell that is not clean has no clean reader) and *consistent* (a derived cell that is not dirty holds its rule applied to its sources' current values).
      - Both `write` and `refresh` keep it. `refresh(id)` leaves `id` clean, never makes a clean cell unclean, and cleans nothing ranked above `id`.
      - Theorem `clean_is_from_scratch`: a clean cell's value equals `eval`, the from-scratch evaluation of the whole graph. So `read` (refresh, then the value) returns exactly `eval` after any sequence of writes and reads, starting from a graph whose derived cells are all dirty (`lemma_all_dirty`).
      - Two Verus lessons from this proof. `#[trigger] a == b && c` did not trigger as intended; explicit `#![trigger ..]` did. A recursive spec fn (`eval`) in an exec postcondition derailed unrelated proofs until it was made `#[verifier::opaque]` and revealed only in the theorem. `refresh` is split into `refresh_sources`, `clean_checked` and `run`, mutually recursive under the lexicographic measure (rank, step), which made the proof stable.
    - **The `filter_map` queue (`verus/queue.rs`, 8 items).** This models `Graph::raise` with its owner hook and the driver's drain.
      - Invariant: every entry that is not clean is in its driver's queue, and its driver is not clean.
      - `raise` and `drain` keep it, and `drain` leaves the driver clean.
      - `lemma_clean_driver`: a clean driver's entries are all clean. Every read of a `filter_map` output refreshes the driver first, so entries run only inside their driver's run. This is the `unsafe` argument in `EntryRule::run`, previously informal.
    - **Hold atomicity (`verus/holds.rs`, 18 items).** This models union-find with path compression (a ghost level for termination), `union`, a fetch counted in its group (`count`), and its landing (`land`).
      - `find` returns the root and keeps every root. `union` moves one class into the other.
      - Invariant `counts`: a root's `in_flight` equals the number of counted fetches in its class, kept by every operation, with no overflow.
      - Theorem `lemma_commit_is_atomic`: a root with no flights has no counted fetch in its class, so a merged hold commits only when every fetch in every merged part has landed.
    - **What the models leave out.** They are models of the engine's algorithms, not the engine's Rust code.
      - Sources are fixed per cell; the engine re-tracks them each run.
      - Every read reads all aspects.
      - Cycles are excluded by ranks (the engine panics on them).
      - An entry's refresh is modelled as making it clean, which is justified by `refresh` never making a clean cell unclean.
      - Hold groups' effect on what reads see (copy-on-write) is covered by tests and Miri, not proofs.

35. **The contract, proved with dynamic dependencies (`verus/semantics.rs`, 35 items; replaces `consistency.rs`).** Entry 34's model fixed each cell's sources. Here a rule is a *reader program*: `Rules::step` gives the next cell it reads from the values read so far, and `Rules::result` its value. `if cx[flag] { cx[a] } else { cx[b] }` is such a program.
    - **`run`** interleaves refresh and read, as the engine does. It records what it read (`sources`) with their versions (`seen`).
    - **Invariant:**
      - closed (a cell that is not clean has no clean reader);
      - consistent (a derived cell that is not dirty has run; its sources are what its rule reads against the current values, and its value what it computes from them);
      - minimal (a cell that is not dirty saw its sources' current versions; a dirty one that ran has a source whose version moved; seen ≤ version).
    - **Two theorems give the user contract (crate docs, "What you can rely on"):**
      - `clean_is_from_scratch`: a clean cell equals `eval`, the level-by-level from-scratch evaluation. So `read` returns it.
      - `run` requires a dirty cell, and that it never ran or something it read moved. Every call site proves it, so a rule runs only when needed.
    - **Proof notes:**
      - A recursive spec call inside a closure did not unfold (fuel); level-by-level `eval_all(h)` avoids recursion inside closures.
      - Rules' locality (`lemma_trace_local`: a trace is decided by the values of the cells it reads) carries most of the reasoning.
      - The run's closing argument is one lemma over the end-of-reading, recorded, marked and final states (`lemma_ran`).

36. **Randomized testing of everything the proofs leave out.** Each test runs seeded random operations on the real engine and compares with a from-scratch reference. `FUZZ_SCALE=n` multiplies the iterations for soak runs.

    | Not covered by proofs | Test |
    | --- | --- |
    | The Rust scheduler: subscriber index, cursor tracking, dynamic reads | `fuzz_core::dynamic_graphs_are_consistent_and_minimal`. Rules branch on what they read, and instrumentation checks rule 2 on the engine: every run must have a cell it read last time whose version moved, with versions counted by the test. |
    | Panics in rules | `fuzz_core::panicking_rules_recover` |
    | Cycles | `fuzz_core::cycles_panic_and_the_graph_stays_usable` |
    | Aspects | `fuzz_core::field_reads_are_consistent_and_minimal` |
    | Effect delivery | `fuzz_core::effects_apply_once_per_transaction_with_consistent_values`, `effect_feedback_settles_to_the_fixpoint` |
    | Writable derives | `fuzz_core::writable_derives_hold_writes_until_a_source_moves` |
    | Collections, projections, folds, per-key readers (minimal) | `fuzz_collections::collections_match_references_and_key_readers_are_minimal` |
    | Family collection | `fuzz_collections::families_are_collected_under_churn` |
    | Effect lifecycle (dispose, self-dispose, stale handles) | `fuzz_async::effect_churn_frees_and_reuses` |
    | Transitions: what reads see (no mix, dependent answers, held inputs, effects), settling | `fuzz_async::transitions_never_show_a_mix_and_settle_to_the_reference` |
    | Quiet reloads | `fuzz_async::reloads_are_quiet` |

    **Mutation testing.** Nine deliberately broken engines were each caught by at least one test: no hold merging, effects that never hold, inputs not held, no held copies, no equality cutoff, check-marked cells cleaned without looking at their sources, aspects ignored, stale subscriptions kept, and the old `filter_map` adoption.

    **Bugs found and fixed:**
    - **Panicking member creation.** A family member whose creation panicked (a cycle elsewhere) kept its "being created" placeholder: every later read reported a cycle, and its node leaked. An unwind guard in `create_member` now forgets the placeholder and frees the node.
    - **`filter_map` adoption violated rule 2.** A reader of an absent `filter_map` key re-ran when the key arrived in the source filtered out. The adopted flag is now notified when the entry's output first changes.
    - **Disposed effects leaked.** Their compute node, output node and compute closure were freed only when the root ended. They are now freed on `dispose`, and slots are reused under a generation, so a stale `Effect` disposes nothing.

    Each bug has a focused regression test (`lifecycle.rs`, `keyed.rs`).

37. **Child scopes (2026-12-02, user decision; reverses "No child scopes" below).** craft_ui moves onto this engine, and its components keep state that comes and goes with them: a text field's caret and history, a popover's open flag, a list row's own cells. Keying all of it by element (the alternative) checks a use after unmount only at run time and makes element identity the contract; scopes make it a compile error. `Cx::scope` and `Cx::scope_in` run a build closure higher-ranked over the scope's lifetime `'b`; `Scoped`'s creators (`input`, `derive`, `writable`, `effect`, `on_cleanup`, `alloc`, `task`, `scope`) hand out `&'b` handles the scope owns. `Cx::dispose_scope` ends children first, then runs cleanups (newest first), disposes effects and cancels tasks at once; cells and memory are freed only when the outermost transaction has ended and nothing is flushing, so a handler that disposes its own scope keeps its handles until it returns. `Scope<'b>` (a scope's own token, for `scope_in` later) cannot leave the scope; `Child<'s>` (the maker's ticket) is generation-checked. To let scope handles be read, `Index`/`IndexMut` and the read paths take a handle of any reference lifetime. Collections, families, projections and resources made inside a scope are not yet scope-owned (made with `Scoped::root`, they live with the root). Tests: `tests/scopes.rs` (disposal order, freed once, self-disposal, branch churn reusing node ids, a scope under an ended parent, a keyed list of row scopes), compile-fail doc tests in `src/scope.rs` (a handle stored in the parent, returned from the build); Miri clean. Not yet in the Verus models. `Cx::enter(scope, |cx| ..)` re-enters a live scope from its own handlers and effects (which get only `&mut Cx`), so work they start (a refresh's fetch) is owned by the scope and stops with it; without it, simulated MVVM apps needed relay cells and root-owned tasks (`ui/mvvm-sim/FINDINGS.md`). Test: `a_handler_re_enters_its_scope`.

38. **Handlers are engine nodes (2026-12-02, user decision).** A host (craft_ui's element graph) used to keep raw pointers to handler closures in scope memory, sound only by an ordering argument (remove the element before freeing the scope) and a pin protocol (`Cx::pin`/`unpin`) around each dispatch. Now `Scoped::handler(|cx, &E| ..)` stores the closure in a root slot the scope owns and returns `HandlerId<E>` (slot and generation, no lifetime); `Cx::call(id, &e)` checks the generation, takes the closure out of its slot, runs it in its scope inside a transaction and puts it back unless the scope ended meanwhile (then it is dropped before the scope's memory, which goes at the end of the outermost transaction). Ending a scope bumps its handlers' generations and drops them; a running handler is dropped when it returns; a re-entrant call of a running handler does nothing. The event is passed as `&dyn Any` and downcast, so a mismatched id cannot misread it. `Cx::pin`/`unpin` and the `pins` count are removed. Tests in `tests/scopes.rs` (in scope, stale, self-disposal, slot reuse), Miri clean. In the Verus models since entry 39.

39. **Generations never wrap; stale ids are proved silent (2026-12-02).** Scope, handler, effect and task ids are a slot and its generation, and every generation was bumped with `wrapping_add`: after 2^32 reuses of one slot a stale id would match a new occupant (call another scope's handler, cancel another task). A slot whose next generation would reach `u32::MAX` is now retired instead of reused (`stop_scope`, `free_ended`, `dispose`, `spawn`), so no id is issued with `u32::MAX` and none wraps. `verus/slots.rs` models the scope and handler slot tables (issue, end, free, retire) and proves the invariant those keep and `lemma_only_the_current_id_answers`: an issued id that answers is its slot's current one, so once its slot ends no earlier id answers again, whatever reuses the slot (10 items, in `check.sh`). `verus/disposal.rs` models `stop_scope` (take the children, stop each newest first, end the scope, leave the parent's list) and proves it keeps `closed`, that no live scope is ever under an ended one, also while a disposal is under way, along with the tree's well-formedness, and that it ends the scope and revives nothing (4 items, in `check.sh`). Not modeled: the freeing of a scope's nodes; the scheduler and semantics proofs cover the graph of live nodes, and freed nodes leave it whole, with their edges, outside any transaction (`free_ended`), tested by `tests/lifecycle.rs` and the fuzzers.
40. **Scopes own collections, families, projections and resources (2026-12-02).** `Scoped::keyed`/`family`/`filter_map`/`resource` return `&'b` handles. A collection type that makes nodes after its creation implements `OwnedNodes` and is listed in `ScopeRec.collections`; `free_ended` asks each for its nodes (entries, absent-key flags, members, adopted flags, drivers) before freeing the scope's arena, and gives a projection's `Graph::maps` slot back (`free_maps`). Reads and writes take handles of any lifetime (`at`, `get`, `insert`, ...), so `Collection` did not need its own refactor: a scoped handle is cast to `'s` only inside the engine, where the scope frees the rule before the memory goes. A resource ends with a cleanup (`end_resource`): its task is cancelled, its count in its hold released (so a hold it shared commits without it) and it leaves the hold's and the reloads' lists. Tests in `tests/scopes.rs` run each over 1,000 scope lifetimes with a flat node count, and fail with the freeing removed.

41. **Actions and optimistic cells (2026-12-03, user request: Solid 2.0's newer primitives).** `Cx::optimistic(source)` makes a cell that shows `source` unless `Cx::set_optimistic` wrote it; `Cx::action(start, done)` runs a mutation as a hold group whose own future counts as one fetch in flight. A `reload` made inside an action is not quiet: the resource joins the action's hold (Solid's `refresh` of a target the action `affects`). Optimistic writes made in an action are undone when its hold commits, in the same round as the reloaded answers reveal (`commit_ready`), so a reader goes from the optimistic value straight to the server's; outside actions they are undone when their transaction ends, as Solid reverts writes made outside a transition. A later action's write is not undone by an earlier action's end (each write records its action). `cancel_action` drops the future, skips `done` and undoes the writes. `join_action`/`leave_action` let other async work keep an action open (craft_ui's own resource joins on a reload inside an action). Scoped variants (`Scoped::optimistic`, `Scoped::action`, `Scoped::loading`, `Scoped::catch`) belong to their scope: a scope's action ends with it, and its optimistic cells drop their pending undos first. Counterexample: `an_optimistic_input_flashes_back_while_its_reload_is_in_flight` (an input cleared with a reload shows the old value while the reload is in flight). Tests: `tests/actions.rs` (the hold and its effect sequence, no reload, failure, two actions on one cell, cancel, writes outside actions, joined work, a scope's action), Miri clean. Not yet in the Verus hold model, which this extends only by one more in-flight count per action.

42. **Effects skip equal results (2026-12-03, user decision).** An effect's `apply` used to run after every transaction in which its `compute` re-ran, equal result or not ("put a derive in front"). craft_ui's library tests found the cost: an effect reading `cx[model].menu` and counting into the same model re-ran itself to the round limit. Now the effect keeps its last result (`EffectCompute::last`) and a recompute equal to it reports no change, as a derive's does, so the output is never marked and `apply` does not run; as Solid 2.0's `createEffect(compute, effect)`. `effect` requires `T: PartialEq + Clone` (the kept copy). A zero-sized result (`()`) could never change, so `apply` would run once: an inline `const` assertion makes that a compile error at the call (in `Scoped::effect` and craft_ui's wrappers, whose instantiation note names the caller's line). craft_ui had three such effects, which tracked an environment version for its side effect and resolved the theme or region in `apply`; `env::track` now returns the version, and they return it. An effect reading a whole model now applies only when the part it returns changes; to not even recompute, read through a `model!` field projection (`cx[app.menu()]`), which tracks that field's aspect alone (`tests/aspects.rs`). Tests: `core.rs` (`sinks_writing_each_other_in_place_settle_on_equal_values`, which replaces the in-place round-limit test: an in-place write is a change, but the equal result now stops the pair; `sinks_that_never_agree_hit_the_round_limit`; `an_effect_on_one_field_of_a_model_skips_writes_to_others`), craft_ui's `tests/library_state.rs`. The Verus models do not model `apply`; equality is decided after the graph's marking, which they cover.

## Counterexamples kept as tests (`tests/counterexamples.rs`)

| Primitive | Counterexample | Status |
| --- | --- | --- |
| Input vs derive | An input cannot follow another cell | Both exist |
| Effect vs derive | A derive with side effects loses them | Both exist |
| Keyed | A map in one cell re-runs all 100 readers when one key changes | Fixed: 1 re-run |
| Fold | A derived count re-scans everything: 500,500 visits for 1,000 inserts | Fixed: 1,000 visits |
| Action | An optimistic input cleared with a reload flashes back to the old value while the reload is in flight | Fixed: held until it lands |

## Deviations from the design doc

- **Cycles panic in every build** (soundness, entry 5). Round-limit overflows are reported through `take_diagnostics`.
- **No child scopes** (superseded by entry 37). Everything with a handle is created in setup or an event and lives with the root; nothing can dangle, because handles are references into root storage. What comes and goes is keyed: collection and projection entries, family members (collected when nothing reads them), and effects (disposable). Row-local state is a collection or family keyed by the row's key; a list renderer is an effect over `keys` that diffs.
- **No `Entry` handles with a row lifetime.** Rows read their entry with `cx.get(collection, key)`, which tracks that key only. Column projections (`tasks.done()`) are a `project` over the field.
- **Collections are ordered by key** (`K: Ord`), not by insertion, and have no `move_to`; an ordering is a projection whose value is the order.
- **Groupings re-run in full** (a `project` that calls `reconcile`), as in Solid 2.0. Per-entry work is `filter_map`.
- **Joins and `distinct`** are not linear and have no primitive: a join is a `family` reading both sides, `distinct` is presence `()`.
- **Folds take a pure `map(&K, &V)`** over an abelian group; a contribution cannot read other cells.
- **Async is host-driven**: the engine polls futures only from `Cx::poll`/`App::poll` with the host's waker. It has no executor or timers. Unlike Solid 2.0, a derive cannot return a future and suspend its readers, and async follows Solid 2.0's rules except for the deviations pinned in `tests/async_spec.rs` (entry 32).
- **Depth-bounded layout rounds** (§11.4, ResizeObserver-like) belong to the UI's layout output, not the engine; the engine bounds feedback by `ROUND_LIMIT`.
- **Benchmarks** run the §21 workloads (`cargo run --release --example bench`) but do not yet compare against Leptos, Dioxus or Floem.
- **Proofs** cover write marking, glitch-freedom of refresh (clean ⇒ from-scratch value), the `filter_map` queue invariant and hold atomicity, as models (entry 34). Effect delivery, transitions' copy-on-write and the engine's Rust code itself are covered by tests and Miri.
