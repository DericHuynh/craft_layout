# Craft Reactive State Engine

> **Historical.** The craft_reactive specification. craft_ui runs on craft_planes instead (`reactive/planes/README.md`); `reactive/DESIGN_LOG.md` records what implementing this changed.

## Design Specification — Lazy, Synchronous, Borrow-Checked Fine-Grained Reactivity

**Status:** Proposed architecture (revision 2: lazy memos, one memo kind, native mutable indexing)\
**Language:** Rust (`no_std` + `alloc`, single-threaded)\
**Target:** Craft UI\
**Execution model:** Push invalidation, pull evaluation, deferred watchers\
**Safety model:** Branded root lifetimes, scope-bound handles, one audited cell invariant

---

## Revision notes

Revision 2 changes the original proposal in five ways. Breaking changes were allowed; the goal is the best long-term ergonomics that stay sound and easy to reason about.

| Change | Replaces | Why |
| --- | --- | --- |
| Memos are lazy: invalidated on write, recomputed on read | Eager stabilization inside every write | It makes `cx[count] += 1` sound (§7.3), skips memos nobody reads, and gives glitch freedom and exact cycle detection without a topological sort. |
| One memo kind that may read any state or memo | Source computations, composed computations (`compute_from`), terminal computations | Chains of memos are the common case. Cycles are caught at the read that closes them (§10). |
| Effects are memos with a watcher | A separate effect/terminal computation kind | A tracked part and an untracked part are a memo plus a callback (§11). |
| Two context types | Six permission rows | Tracked contexts are read-only and write contexts are untracked (§8). |
| Change aspects derived from the write path | `update_if` and other reported booleans | The API knows which field was written, so a write cannot under-report (§14). |

Revision 3 follows a simulated project (Appendix A), a todo app written against revision 2:

| Change | Replaces | Why |
| --- | --- | --- |
| `watch(sources, \|cx\| ..)` with a plain `&mut Cx` | `observe(h, \|cx, value, previous\| ..)` | The value was moved out of the node for the call, which forced clones, and the previous value was almost never used. A watcher reads what it needs through `cx`. |
| `cx.spawn(future, \|cx, output\| ..)` | Resources as the only async primitive | Loading, saving and other one-shot work needs a task whose result arrives with write permission and by value. |
| `&'r Entry<T>` handles in collection rows | Fallible `get` and `get_mut` everywhere | A row lives exactly as long as its key, so its reads should not be fallible, and field writes through the entry should mark only that field. |
| Column projections (`cx.iter(tasks.done())`) and `cx.retain` | Whole-entry iteration, collect-then-remove loops | A filter that reads one field should not re-run when another field changes. |
| Widgets bind to places (`checkbox(entry.done())`) | A memo to read plus a handler to write | One handle gives two-way binding. |

Revision 4 follows a second simulated project (Appendix B), a notes app:

| Change | Replaces | Why |
| --- | --- | --- |
| `cx.entries(list)` yields `Entry` handles | Multi-field projections | Reading fields through the entry tracks exactly the fields read. A projection that hands out `&T` while subscribing to a subset of fields would let code read an untracked field and go stale. |
| `for_key(list, key, \|cx, entry\| ..)` | `get`/`get_mut` for a selected item | An editor for the selection gets the same row-scoped `Entry` as a list row. |
| `cx.selector(state)` | A per-row memo comparing against the selection | Changing the selection re-runs only the old and new rows. |
| `spawn` returns a `Task` handle; resources cancel superseded tasks | Hand-kept cancellation | Debounce is a resource whose async part sleeps first. |
| Platform services take `&Cx` | `cx.window()` needing `&mut Cx` | `cx.window().set_title(&cx[title])` compiles; services are command queues, not reactive values. |
| `for_each` over any memo of keyed items | `for_each` over collections and key memos only | Derived lists (a map of tag counts) render with keyed rows too. |

Revision 5 follows a third simulated project (Appendix D), a kanban issue tracker:

| Change | Replaces | Why |
| --- | --- | --- |
| `cx.listen(stream, \|cx, item\| ..)` | Re-spawning after every message | Sockets, timers and other streams deliver many items; each item gets its own transaction. |
| `for_groups(list, group, ..)` with row scopes keyed across groups | One `for_each` per group | A card dragged to another column keeps its row (hover, menus, loads) instead of being disposed and recreated. |
| Layout outputs as states (`node.width()`), written after layout | No way to read layout results | Responsive UI reads the last frame's sizes; a change starts a bounded next round. |
| `cx.bind(a, b, to, from)` for two-way sync | Two watchers writing each other | Watchers that write each other with `cx[h] = v` ping-pong until the round limit; `bind` compares with `PartialEq`. |
| `cx.family(\|cx, key\| ..)` and resource families | App-level caches | Ten cards with one assignee share one avatar load. |
| §12.2 corrected | "A value that changes back does not notify" for every value | A state written in place keeps no old value; only memos and `set` can detect a change back. |

Revision 6 follows a fourth simulated project, a chat client (Appendix E), and then merges primitives that turned out to be the same thing:

| Now | Merges | Why |
| --- | --- | --- |
| `run(source, f)` | `spawn`, `listen` | A future is a stream of one item. |
| `watch` | `watch`, `effect` | Services take `&Cx`, so a watcher reads a value and hands it to a service directly. |
| `resource(f)`, a memo whose function returns a future | Two-closure `resource`, `resource_family` | The synchronous part is the tracked key; a family of resources is a `family`. |
| `family(f)` builds any handle per key | `family` of memos only | Memos, resources and state per key, one rule for sharing and disposal. |
| `cx.is(h, &v)` | `selector` | Selection is a tracked equality read, not an object. |
| `for_each(source, ..)` | `for_each`, `for_key`, `for_groups`, `virtual_list` | `Option<K>`, key memos and index groups are sources; virtualization is `.window(range)`. |
| `state` with `#[derive(Model)]` | `model` | A model is state whose type has fields. |
| `index(list, key, order)` (new) | Filter-and-sort memos, `for_groups`' grouping | Per-group lists and counts that re-run only for the entry that changed. |
| Two watchers with `set` | `bind` | Two lines of plain code; the round-limit diagnostic catches the `cx[h] = v` mistake. |

The appendices record the projects as they were written, against earlier revisions; their section numbers and names are from those revisions.

---

## 1. Executive Summary

Craft Reactive State is a fine-grained reactive state engine designed around Rust's ownership and borrowing model.

```
let count = cx.input(0);
let doubled = cx.derive(|cx| cx[count] * 2);

cx[count] += 1;

assert_eq!(cx[count], 1);
assert_eq!(cx[doubled], 2);
```

A handle identifies a value; the context grants permission to access it. Reads are native shared indexing and return `&T`. Writes are native mutable indexing or `set`, and are visible immediately. Derived cells are always consistent when read. Outputs (views, effects, layout and accessibility bindings) are delivered once when the current transaction ends.

## 1.1 The compositional core (revision 7)

Following `LAYOUT.md`, the engine has a few primitives and **one combining rule: a cell is a rule over other cells**. Values are attributes, in the sense of the layout engine's attribute grammar: inputs, derived attributes, attributes per key of a structure, and synthesized aggregates with early cutoff.

| Primitive | What it is | Attribute-grammar analogue |
| --- | --- | --- |
| **Cell** | `cx.input(v)`, which you write, or `cx.derive(rule)`, computed lazily with cutoff | An input or derived attribute |
| **Keyed** | A cell per key. Keyed inputs are a collection; a keyed derive (a family) runs its rule per key on demand | An attribute on each node of a structure |
| **Fold** | An incremental aggregation over a keyed cell: count, sum, group by and order | A synthesized attribute with early cutoff |
| **Output** | The host boundary: after each transaction, sinks receive the cells they consume. Events enter as transactions | The solved grammar's consumers (paint reads layout) |

Everything else in earlier revisions is library code over these four:

| Earlier primitive | Composition |
| --- | --- |
| `watch`, `effect` | An output whose sink is a callback with `&mut Cx` |
| `run`, `spawn`, `listen` | A host source that writes an input cell per item, each in its own transaction |
| `resource` | A derived key, plus a run restarted whenever the key changes |
| `family` | A keyed derive |
| `index` | A fold that groups and orders |
| `bind` | Two watches that write with `set` |
| `for_each` | A view-side output that reconciles a keyed cell's rows |
| `selector` | A keyed derive, plus the equality read `cx.is` |
| `transaction` | The host's event boundary; `cx.transaction` remains for tests and grouping |

Each primitive has a counterexample showing that the others cannot replace it. The implementation keeps each one as a test (`reactive/tests/counterexamples.rs`):

- **Input and derive.** `count` must be writable, and `doubled` must follow `count`. A derive cannot be written, because its rule would overwrite the write. An input cannot follow anything.
- **Keyed instead of a cell holding a map.** A `Cell<HashMap<K, V>>` cannot track keys individually: toggling one task re-runs every reader of the map.
- **Fold instead of a derive over a keyed cell.** A derived count re-scans every entry on each insert. That is O(n) per change where O(1) is possible, against the goal that work follows what changed, not graph size.
- **Output instead of a derive with side effects.** A derive is lazy, so one that nobody reads never runs, and it may also run more than once. Only something the host pulls after each transaction is delivered exactly once.

Implementation (`reactive/`, `reactive/DESIGN_LOG.md`) fixed three details of the types:

- Handles are `&'s Input<'s, T>` and `&'s Derived<'s, T>`. They are still plain references, so closures that capture only handles need no `move`. The cell types carry the root's invariant brand, because a bare reference can be shortened into another root.
- The context is `Cx<'s, 'env: 's>`, as in `std::thread::scope`, so rules and sinks may borrow anything that outlives the root, not only `'static` data.
- A sink is a closure `FnMut(&mut Cx)`, not a trait: rustc infers closure argument types only from `Fn`-family bounds.
- The API is nine operations: `input`, `derive`, `effect(compute, apply)`, `keyed`, `filter_map`, `project`, `family`, `fold`, `task`; plus `root`/`App` and the `model!` macro. Split effects and projections come from Solid 2.0; see `reactive/DESIGN_LOG.md`, entry 13.
- `effect(compute, apply)`: `compute` reads like a derive; `apply` receives its result with `&mut Cx`, once at creation and then after each transaction in which `compute` re-ran. It replaces outputs, `bind` and list reconciliation.
- `filter_map(source, |cx, key, value| Option<W>)`: a collection mapped entry by entry, as Solid's `mapArray`. Each source entry has its own cell; a change to the entry, or to a cell its map read, re-runs that entry alone, and a reader of one output key depends on that entry alone. Filters and maps are `filter_map`s, and they keep their values.
- `project(|cx, out| ..)`: a derived collection whose rule edits its previous output, a `Draft` (`insert`, `remove`, `get_mut`, `clear`, or `reconcile(pairs)` to replace it, diffed by key), as Solid 2.0's `createProjection`. A reader of one key re-runs only when that key's value changes. The rule re-runs when what it read changes, and does as much work as it is written to do. Selections and groupings are projections.
- From Solid 2.0, built on the nine: `writable(|cx| ..)`, a derive that may also be written, its write holding until something its rule read changes (an edit field seeded from a prop); `cx.on_cleanup(|cx| ..)` inside an effect's `apply`, run before the next `apply`, on dispose and when the root ends (outside an `apply`: when the root ends); and `resource(source, fetch)`, the latest output of a future restarted when `source` changes, read as `cx[res]` (the previous output is kept while the next loads), with `is_pending` and `reload`. A resource is an effect whose `apply` starts a task and cancels it on cleanup.
- Async follows Solid 2.0's rules (`reactive/tests/async_spec.rs`, one test per rule: F-2, F-4/F-5, F-9, D-8, D-9, D-22, D-23, D-25, D-41, S-4, S-11, RFC 05):
  - **Loading and pending.** An async value is *loading* until its first answer commits: reads outside rules see `None`, effects that read it are withheld, and `loading(content, fallback)` shows its fallback. A new question makes it *pending* (`is_pending`): it starts a hold, which keeps the committed answer, holds the input writes that asked, and holds everything derived from them, until the answer commits.
  - **Holds merge.** Holds read together by one run merge, and so do holds started by one write; they reveal together when their last fetch lands. `latest(h)` shows the in-flight value.
  - **Effects, reloads, boundaries, errors.** Effects that depend on a hold wait and run once at commit, and unrelated writes show at once. `reload` re-asks quietly. A dependent question waits for its source's answer, never asking with a stale key, and then joins its hold. A loading boundary is disarmed after its first content. Errors are answers (`Result`), staged like values; `catch` shows them at commit, and `reset(h)` re-asks quietly.
  - **Deviations.** Writes are visible within their own tick (no microtask batching). A plain read of a held input shows the written value, because in-place mutation keeps no old copy; what derives from it is held. A cell first evaluated during a hold shows the transition's value.
- `family(|cx, this, key| ..)` derives a cell per key on first read and collects it when unread; `fold(collection, map)` aggregates incrementally over collections and projections.
- Cycles panic; Verus users can prove there are none (§10). There are no child scopes; what comes and goes is keyed or a disposable effect. Async is host-driven: `task(future, done)` delivers through `cx.poll(waker)`.
- The full list of what was built, changed or left out is in `reactive/DESIGN_LOG.md`.

The sections below describe the earlier API names. Where they differ, §1.1 and the crate's documentation are authoritative: `state` is `input`, `memo` is `derive`, and `watch` is an output with a callback sink.

---

## 1.2 The model: an attribute grammar over keyed structures

The primitives are the constructs of an attribute grammar evaluated on demand, over structures that change.

**Structures.** A structure is a finite set of nodes named by keys, `K`. The root is the structure with one node, `()`. A collection (`keyed`) is a structure whose node set the program writes.

**Attributes.** An attribute assigns each node of a structure a value, `K → V`.

| Kind | Definition | Primitive |
| --- | --- | --- |
| Intrinsic | Given from outside | `input` (on the root), `keyed` (per node) |
| Defined by an equation | `a(k) = f(attributes read)` | `derive` (on the root), `family` (per node, may read other nodes' attributes: a reference attribute grammar) |
| A per-node attribute of a collection | Each entry's equation reads that entry | `filter_map` (an equation instance per entry) |
| A derived structure | One equation computes a structure and its attribute | `project` (a higher-order attribute, edited in place) |
| Collection | Each node contributes to one aggregate | `fold` |

**Evaluation** is demand-driven, as in JastAdd. An attribute is computed when read, cached, and invalidated when what its equation read changes. Equality cuts propagation, and a projection's readers see only the keys whose values changed.

**The grammar must be non-circular.** At run time, a read that reaches itself panics. Statically, Verus ranks are a circularity test: ranks fall along every dependency, as in the ordered attribute grammars of Kastens.

**Folds are linear, so they are incremental.** A fold's contributions live in an abelian group (counts, sums, tuples of them). Its value is the sum over all nodes, so a change to one node costs its old contribution out and its new one in, whatever the size of the structure.

**Per-entry attributes are incremental; whole-structure equations are as incremental as they are written.** A `filter_map` instantiates its equation once per entry, so a change costs the changed entries' equations, O(1) per entry, and marks only their readers: an entry is queued with its projection when it leaves the clean state, so the projection re-runs queued entries instead of checking all of them. A `project` rule is one equation over the whole output; it re-runs when what it read changes and edits a draft of its previous output, so it costs what its edits cost (a selection moves one key), or a pass over the output if it calls `reconcile`. Groupings are projections and re-run in full, as in Solid 2.0. An earlier revision made every projection a linear collection attribute summed per key; it was reverted for simplicity (`reactive/DESIGN_LOG.md`, entries 27–28).

**The boundary** sits outside the grammar. Events write intrinsic attributes in transactions; `task` delivers the outputs of futures as such events. Consumers read attributes after each transaction (`effect`), as a renderer reads a solved layout.

The layout engine (`LAYOUT.md`) is the same model specialized to trees: intrinsic style attributes, synthesized intrinsic sizes, inherited available space, and, in this engine's terms, a solver that evaluates them in dependency order.

## 2. Design Goals

### 2.1 Primary goals

- Compile-time prevention of conflicting borrows of reactive values.
- Immediately visible writes and always-consistent memo reads.
- Native syntax: `cx[h]` to read, `cx[h] = v`, `cx[h] += 1` and `cx[h].push(x)` to write.
- Fine-grained, dynamic dependency tracking, down to struct fields.
- Glitch-free propagation.
- Zero-copy reads of arbitrary Rust values; in-place mutation of non-`Clone` values.
- Copyable, one-word, scope-bound handles; no reference counting.
- Compile-time prevention of cross-root access and of handles outliving their scope.
- No runtime borrow-conflict panics; no reliance on destructors for correctness.
- No mandatory procedural macros, mutation queues, or manual flushing.
- Few concepts, one rule each.

### 2.2 Secondary goals

- No allocation for reads or for steady-state writes.
- Work proportional to what changed and what is read, never to graph size.
- A small, verified unsafe core.
- Integration with Craft layout, rendering, input and accessibility through one watcher mechanism.

### 2.3 Non-goals

- Preventing application panics, or proving termination of user functions.
- Enforcing closure purity beyond what read-only contexts give.
- Observing interior mutation performed outside the reactive API (`Cell` inside a state).
- Multithreaded reactive state.
- Intentional cyclic computations: a cycle is a programming error, reported (§10).

---

## 3. Public API

### 3.1 State

```
root(|cx| {
    let count = cx.state(0);
    let name = cx.state(String::from("Craft"));

    assert_eq!(cx[count], 0);
    assert_eq!(cx[name], "Craft");
});
```

Handles are typed, `Copy`, and one word. The context is the only way to reach the value.

### 3.2 Reading

```
let tasks = cx.state(Vec::<Task>::new());

cx[tasks].len();
for task in &cx[tasks] { println!("{}", task.title); }
```

Indexing returns a plain `&T`: no guard, clone or snapshot. Inside a memo or an watched memo, indexing also records a dependency.

### 3.3 Writing

```
cx[count] = 5;
cx[count] += 1;
cx[visible] = !cx[visible];
cx[tasks].push(Task::new("Write the engine"));
cx.set(name, "Craft".into());   // no-op if equal
```

| Form | Change detection |
| --- | --- |
| `cx[h] = v`, `cx[h] op= v`, `cx[h].method()` | Always counts as a change (there is no old value to compare). |
| `cx.set(h, v)` | Compares with `PartialEq`; an equal value changes nothing. |
| `cx.replace(h, v)`, `cx.take(h)` | Always a change; returns the old value. |

Memos cut off unchanged results, so an assignment that rewrites the same value re-runs only the memos that read it directly.

One borrow-checker rule to know: an argument cannot read the context while a method call holds `cx[h]` mutably.

```
cx[tasks].push(cx[draft].clone());   // error[E0502]
let task = cx[draft].clone();
cx[tasks].push(task);                // fine
```

`cx[a] += cx[b]` and `cx.set(a, cx[a] + 1)` do compile (two-phase borrows).

### 3.4 Memos

```
let remaining = cx.memo(|cx| cx[tasks].iter().filter(|t| !t.done).count());
let label = cx.memo(|cx| format!("{} left", cx[remaining]));
```

A memo's value type must implement `PartialEq`: an equal result stops propagation. Wrap a type without useful equality in `Fresh<T>`, which always counts as changed.

### 3.5 Watchers

```
cx.watch(label, |cx| log::info!("{}", cx[label]));
cx.watch((tasks, filter), |cx| store::save(cx.iter(tasks)));
cx.watch(title, |cx| cx.window().set_title(&cx[title]));
```

`watch(sources, f)` runs `f` once at the end of every transaction in which any of `sources` changed (with its aspects, so `app.title()` watches only the title). `sources` is a handle or a tuple of handles. `f` receives `&mut Cx`, reads untracked, and may write: its writes start the next round (§11.2). Watchers are the one way to run side effects.

Watchers that write each other's sources should write with `set`, so an equal value stops the exchange. Written with `cx[h] = v`, they would wake each other every round; the round-limit diagnostic names them and says so.

### 3.6 Async work

```
cx.run(store::load(), |cx, loaded| if let Ok(list) = loaded { cx.extend(tasks, list) });   // a future: one item
cx.run(socket.events(), |cx, event| apply(cx, event));                                     // a stream: every item
cx.run(timer::every(MINUTE), |cx, _| cx[now] = clock::now());
```

`run(source, f)` takes any future or stream; a future is a stream of one item. The source is polled outside any context, and each item is delivered as `f(&mut Cx, item)` in a new transaction. A source belongs to the current scope and stops with it. `run` returns a `Task` (`Copy`); `cx.cancel(task)` stops it early. A source cannot borrow the context, so nothing holds a borrow across an `.await`.

### 3.6.1 Platform services

Window, clipboard, timers, sockets and other platform services take `&Cx`. They queue commands for the platform rather than holding reactive values, so a watcher can read a value and hand it to a service without cloning it.

### 3.7 Closures without `move`

Handles are shared references (§6.2), so closures that use them need no `move`, whether they read or write:

```
let count = cx.state(0);
let doubled = cx.memo(|cx| cx[count] * 2);
button("+").on_click(|cx, _| cx[count] += 1);
text(|cx| format!("{} × 2 = {}", cx[count], cx[doubled]));
```

When a closure uses a place whose type is a shared reference, Rust copies the reference into the closure instead of borrowing the variable that holds it. The closure therefore borrows nothing from the function that builds it, and E0373 ("closure may outlive the current function") does not arise. This holds for handles bound with `let`, for handles in a struct of handles (`cx[h.tasks]`), and for row parameters used by closures inside the row (`entry`). All three were checked with rustc (edition 2024).

This depends on the context having **one** generic `Index` impl, `impl<'a, H: Read + ?Sized> Index<&'a H> for Cx` (and the same for `IndexMut`), with every handle kind (state, memo, entry, field projection) implementing `Read`. With two separate `Index` impls, rustc no longer copies the reference into the closure, and every closure needs `move` again (checked: one impl compiles, two give E0373).

`move` is needed only for what any Rust closure needs it for: capturing an owned value that is not a reference.

| The closure captures | Example | `move`? |
| --- | --- | --- |
| A handle | `\|cx\| cx[count] * 2` | No |
| A handle, writing | `\|cx, _\| cx[count] += 1` | No |
| A struct of handles | `\|cx\| cx[h.tasks].len()` | No |
| A field projection, inline or bound to a local | `\|cx\| cx[app.title()]`, `\|cx\| cx[title]` | No |
| A row parameter, from a closure inside the row | `\|cx\| cx[entry.done()]` | No |
| A `&'static str` or other shared reference | `\|_\| label.len()` | No |
| A function or constant | `\|_\| default_title()` | No |
| A `Copy` value that is not a reference | an id: `move \|cx\| cx[selected] == Some(id)` | Yes |
| A number computed outside | `move \|cx\| cx[count] + offset` | Yes |
| An owned value | a `String`, a `Vec`, a service object: `move \|_\| name.len()` | Yes |

When `move` is missing, rustc reports E0597 or E0373 and suggests `move`. Adding `move` to a closure that also captures handles is fine: handles are `Copy`.

Two habits avoid most `move`s:

- Read ids from handles instead of capturing them: `entry.key()` inside the closure, not a `key` variable outside it.
- Compute derived numbers inside the memo instead of capturing a precomputed one.

Every row of the table above was checked with rustc (edition 2024).

### 3.8 Core operations

| Operation | Semantics |
| --- | --- |
| `cx.state(v)` | Create state; field projections when `T: Model` |
| `cx.keyed()` | Create a keyed collection |
| `cx[h]` | Read (tracked inside memos) |
| `cx[h] = v`, `cx[h].m()` | Write in place, always a change |
| `cx.set(h, v)` | Write, skipped if equal |
| `cx.replace(h, v)`, `cx.take(h)` | Write and return the old value |
| `cx.untracked(h)`, `cx.is(h, &v)`, `cx.version(h)` | Read without a dependency, compare tracked by value, read a change counter |
| `cx.memo(f)` | A lazy cached computation |
| `cx.resource(f)` | A memo whose function returns a future |
| `cx.family(f)` | A handle per key, created on first read |
| `cx.index(list, key, order)` | An incrementally maintained grouping of a collection |
| `cx.watch(sources, f)` | Run `f(&mut Cx)` after transactions in which a source changed |
| `cx.run(source, f)` | Deliver a future's or stream's items as `f(&mut Cx, item)` |
| `cx.transaction(f)` | Group writes; watchers run once at the end |

That is twelve operations, besides the write forms. Views add one list renderer, `for_each` (§16.2).

---

## 4. UI Integration

```
use craft_ui::prelude::*;

fn counter<'s>(cx: &mut Cx<'s>) -> impl View<'s> {
    let count = cx.state(0);
    let doubled = cx.memo(|cx| cx[count] * 2);

    column()
        .child(text(|cx| format!("Count: {}", cx[count])))
        .child(text(|cx| format!("Doubled: {}", cx[doubled])))
        .child(button("Increment").on_click(|cx, _| cx[count] += 1))
}
```

A text binding is a memo with a watcher that the renderer owns. An event handler is a transaction with write permission. Handles are `Copy` and are moved into closures freely.

---

## 5. Fundamental Architecture

```
        state ──┐
                ├──> memo ──> memo ──┐
        state ──┘                    ├──> watcher (effect, view, layout, a11y)
                                     │
        write: mark dirty (push) ────┘   read: refresh if dirty (pull)
                                         transaction end: deliver watchers
```

| Primitive | Responsibility |
| --- | --- |
| Node | A value with a change state (clean, check, dirty) and subscribers. States and memos are both nodes; a memo also has a function and its last sources. |
| Context | Permission. `Cx` may write and create; `&Cx` reads; tracked reads happen through the memo context. |
| Observer | A callback attached to a node, run at transaction end. |
| Scope | Ownership and disposal. |

There is no separate effect, view or terminal computation kind.

---

## 6. Borrowing Architecture

### 6.1 Identity and permission

A handle identifies a stored value. It does not authorize access. The root's context carries a unique branded permission, as in GhostCell: one root, one brand.

### 6.2 Lifetimes

```
let count: &'s State<i32> = cx.state(0);
let doubled: &'s Memo<i32> = cx.memo(|cx| cx[count] * 2);
let tasks: &'s Keyed<TaskId, Task> = cx.keyed();
// in a row: entry: &'r Entry<Task>
```

Handles are shared references into the scope's storage: one word, `Copy`, with no wrapper type. Being references matters for closures (§3.7). `'s` is the scope lifetime. The root's lifetime is invariant and generated by a higher-ranked closure, so it doubles as the brand. A child scope's closure is higher-ranked too, so its handles cannot be stored anywhere that outlives it: escaping a child scope is a compile error, as is using one root's handle with another root's context.

### 6.3 The one cell invariant

Lazy memos recompute while the context is only borrowed shared, which GhostCell cannot express. The engine therefore owns one small cell type with one invariant:

> A node's value is written only while the node is not clean, and a node leaves the clean state only through `&mut Cx`.

Every shared reference to a reactive value is derived from a shared borrow of the context, so all of them are dead whenever `&mut Cx` exists. A node marked dirty therefore has no live references. A later read refreshes it before handing one out. All `unsafe` code lives in this cell type and in scope storage; both are verified (Verus for the state machine, Miri for the pointer discipline).

### 6.4 Aliasing guarantees

This fails to compile, whether or not `alias` and `tasks` are the same handle:

```
let alias = tasks;
let first = &cx[tasks][0];
cx[alias].clear();
println!("{first:?}");
```

This compiles, because the shared borrow ends before the write:

```
let first = &cx[tasks][0];
println!("{first:?}");
cx[tasks].clear();
```

### 6.5 Borrowing domain limitation

All values of a root share one permission, so a live `&` into one value blocks writing another. This is deliberate. Copy the value out (`let n = cx[count];`), or end the borrow before writing.

---

## 7. Native Indexing

### 7.1 Shared indexing

`impl Index<H> for Cx` returns `&T`. During a memo's computation, indexing also records the dependency (with its aspect, §14).

### 7.2 Untracked reads

`cx.untracked(h)` reads without recording. It is the only way to read a value without depending on it, so it is easy to find in review.

### 7.3 Mutable indexing

`impl IndexMut<H> for Cx` returns `&mut T`. The original design rejected this because nothing signals when the `&mut` is done. Lazy memos remove the need for that signal:

1. `index_mut` takes `&mut Cx`, so no shared reference to any reactive value is alive.
2. Before returning, it marks the node changed and marks its subscribers. The graph already knows about the write, whatever the caller then does with the reference (uses it, leaks it, or panics).
3. Nothing is recomputed until a read or the end of the transaction. By then the `&mut` has necessarily ended, because both require a borrow of the context.

Correctness never depends on a guard's destructor.

---

## 8. Context Permissions

| Context | Obtained in | Reads | Tracks | Writes | Creates |
| --- | --- | --- | --- | --- | --- |
| `&mut Cx<'s>` | Root setup, event handlers, watchers, `transaction` | Everything | No | Yes | Yes |
| `&Cx<'s>` in a memo (`memo(\|cx\| ..)`) | Memo and tracked-part closures | Everything | Yes | No | No |

The rule is: **if you are tracked you cannot write, and if you can write you are not tracked.** Memos are pure functions of what they read. Writing from a memo, or creating state inside one, is a compile error.

The two contexts share the name `cx` in examples. A memo closure receives the tracking context type, which implements only the read operations.

---

## 9. Memos

### 9.1 Model

A memo has a function, a cached value, the sources it read last time, and a state:

| State | Meaning |
| --- | --- |
| Clean | The cached value is current. |
| Check | A source further up may have changed; the sources must be checked first. |
| Dirty | A direct source changed; the memo must re-run. |

### 9.2 Lifecycle

1. **Creation** runs the function once, immediately, so every memo has a value before its handle exists.
2. **A write** marks the written node's subscribers dirty and their transitive subscribers check. A node that is already marked is not walked again, so writes in a loop cost O(1) each after the first.
3. **A read** of a clean memo returns the cache. A check memo refreshes its previous sources in order. If any of them changed, it re-runs; otherwise it becomes clean without running. A dirty memo re-runs.
4. **A re-run** that produces a value equal to the old one keeps the old one and does not count as a change.

Unread memos are never recomputed. Glitches cannot happen: a memo only ever computes from refreshed sources.

### 9.3 Conditional dependencies

```
let price = cx.memo(|cx| if cx[premium] { cx[base] * cx[discount] } else { cx[base] });
```

Each run replaces the memo's source list with what it read, so `discount` stops mattering while `premium` is false.

### 9.4 Purity

A memo may run zero or more times per transaction: zero if nobody reads it, more than once after a dependency change discovered mid-run. Side effects belong in watchers, which run exactly once per transaction that changed their value.

### 9.5 Resources

```
let user = cx.resource(|cx| { let id = cx[user_id]; async move { api::user(id).await } });
// user: &'s Memo<Option<User>>, None until the first result
let greeting = cx.memo(|cx| Some(format!("Hi {}", cx[user].as_ref()?.name)));
```

A resource is a memo whose function returns a future. The synchronous part, before the `async` block, is tracked like any memo. When something it read changes, the function runs again: the old future is dropped, which cancels it, and the new one is polled. Its output is written in a new transaction. Reads before the first output return `None`, and `?` propagates it. Errors are ordinary `Result` values.

A debounce is a resource whose future only waits:

```
let quiet = cx.resource(|cx| { cx.version(notes); timer::sleep(SECOND) });
cx.watch(quiet, |cx| save(cx, notes));
```

### 9.6 Families

```
let unread = cx.family(|cx, channel: &ChannelId| {
    let channel = *channel;
    cx.memo(move |cx| unread_in(cx, channel))
});
text(|cx| cx[unread.get(&ch)].to_string())

let avatars = cx.family(|cx, url: &String| {
    let url = url.clone();
    cx.resource(move |_| images::fetch(url.clone()))
});
```

`family(f)` gives a handle per key. The first read of `family.get(&key)` runs `f` in a new child scope, where it can create memos, resources or state, and returns the handle it builds. Every reader of the key shares it. A key's scope is disposed at the end of a transaction in which nothing read it and nothing watches it. Creating a family member is part of reading, so it is allowed inside memos.

### 9.7 Indexes

```
let by_channel = cx.index(messages, |cx, m| cx[m.channel()], |cx, m| cx[m.at()]);
cx[by_channel.get(&ch)]              // &[MsgId], ordered by `at`
cx[by_channel.get(&ch)].len()        // a count that re-runs only for this channel
```

`index(list, key, order)` groups a collection's entries by `key` and orders each group by `order`. It is maintained incrementally. The key and order functions run per entry, tracked per entry, so a change to one entry re-evaluates only that entry. A group notifies only when its membership or order changes. This replaces memos that filter and sort the whole collection, and it is the source for grouped views (§16.2).

---

## 10. Cycles

A read of a memo that is currently computing is a cycle, and it panics in every build, like a `RefCell` borrow conflict. Returning the previous value instead is unsound: a rule can reach a suspended outer rule's context (through a scoped thread-local), keep the reference past the memo's run, and see it freed by the memo's new value (`reactive/DESIGN_LOG.md`, change 5).

Cycles are only possible through dynamic handle lookup (a handle read from state or found in a collection) or a recursive family whose keys reach themselves. A memo that only reads handles it captured cannot form one, since captured handles were all created before it.

Static prevention is opt-in, through Verus (`reactive/verus/spec.rs`). Every cell has a ghost rank: inputs and collections 0, a derive the rank it is given, a family a rank per key. A rule's reader has the rule's rank and may read only lower ranks, so ranks fall along every dependency edge and a verified program has no cycle. Ranks are erased, so the run-time API is unchanged. Type-level ranks were tried first and rejected: they reject every smuggling route, but a tree of run-time depth needs a new type per level.

---

## 11. Watchers

### 11.1 Delivery

At the end of the outermost transaction, the engine refreshes every watched memo that is not clean. It then calls, in creation order, each watcher one of whose sources changed (by aspect), once, with `&mut Cx`. A memo that re-ran to an equal value did not change.

The watcher reads through the context, so nothing is moved out of a node and nothing aliases. A read inside a watcher is untracked: the watched set is exactly `sources`.

### 11.2 Writing from watchers

Watchers may write. Their writes form the next round of the same transaction: memos are invalidated, and the watchers whose sources changed run again. A round limit (default 64) reports a feedback loop through the diagnostics hook and drops the transaction's remaining deliveries. Debug builds panic.

### 11.3 Views and subsystems

A view binding is a watcher the renderer owns. Layout and accessibility bindings are watchers too. They pass the write's aspects (§14) to the subsystem, so it invalidates only what depends on them.

```
cx.watch(padding, move |cx| layout.set_padding(node, cx[padding]));   // `move`: captures `node`, an id
```

Widgets bind to *places*: any handle that can be read and written (a state, a field, an entry or an entry's field). `checkbox(entry.done())` reads the field and writes it on toggle; `text(entry.title())` reads it without a closure or a clone.

### 11.4 Layout outputs

```
let board = cx.node_ref();
let narrow = cx.memo(|cx| cx[board.width()] < 600.0);
flow(narrow, lanes).node_ref(board)
```

A node's measured size and position are read-only states written by the layout phase after each frame. Scroll offsets are different: they are inputs. `.scroll(offset)` binds an ordinary state, which layout clamps and user scrolling writes, so a watcher can scroll to the bottom with `cx[offset] = f32::MAX`. A read returns the last frame's value (0 before the first layout). A layout result that changes is written as a new round of the frame. Rounds after a layout deliver only to nodes deeper than the shallowest node delivered to in the round before, as ResizeObserver does, so a frame runs at most (tree depth + 1) rounds; what is left waits for the next frame, with a diagnostic.

### 11.5 Cleanup

`cx.on_cleanup(f)` registers `f` to run when the current scope is disposed. Watchers and tasks are disposed with their scope and never run afterwards.

---

## 12. Execution Model

### 12.1 Semantics

- A write is visible to the next read.
- A memo read returns the value its function would compute from the current values.
- Observers run once per transaction, after all writes in it, and only if their value changed.

```
cx[count] = 5;
assert_eq!(cx[count], 5);
assert_eq!(cx[doubled], 10);   // refreshed on read
```

### 12.2 Transactions

Root setup and every event handler are transactions. `cx.transaction(|cx| ..)` groups writes explicitly; nested transactions join the outer one. Tests use `root.update(|cx| ..)`, which ends a transaction and delivers watchers on return.

```
cx.transaction(|cx| {
    cx[first] = "John".into();
    cx[last] = "Smith".into();
    assert_eq!(cx[full], "John Smith");   // memos are consistent inside
});                                       // watchers of `full` run once, here
```

A memo that changes and changes back within one transaction does not notify its watchers: it is refreshed once at the end and compared with its cached value. A state written with `set` compares too. A state written in place (`cx[h] = v`, `cx[h].push(x)`) keeps no old value, so it counts as changed even if it ends where it started.

### 12.3 Glitch freedom

In the diamond `count → doubled, tripled → sum → watcher`, the watcher sees `sum` computed from both new values, because `sum` is refreshed only on read and refreshes its sources first.

---

## 13. Scheduling

The scheduler only touches marked nodes:

- **Marking** walks subscribers with an explicit worklist and stops at nodes already marked.
- **Refreshing** a check node walks its previous sources iteratively, with an explicit stack, before running anything. Deep chains therefore cost heap, not native stack. Native recursion happens only when a re-run reads a dirty memo it did not read last time.
- **Delivery** keeps a queue of marked watchers, in creation order.

A transaction costs O(marked nodes + edges walked + memos re-run), excluding user code.

---

## 14. Change Detection and Aspects

### 14.1 Aspects

Every node has up to 64 aspects, bits saying which part of its value changed. A whole value has all bits. A struct field has its own bit. A collection has a structure bit and an order bit.

Every subscription records the aspects it read. A write marks only the subscribers whose aspects intersect the write's aspects.

### 14.2 The write path decides

Aspects come from what the code wrote, never from a value the user reports:

| Write | Aspects |
| --- | --- |
| `cx[app] = ..`, `cx[app].x = ..` through the whole value | All |
| `cx[app.title].push('!')` | `title` |
| `cx.set(app.count, 3)` | `count`, or none if equal |
| `cx.insert(list, k, v)` | structure |
| `cx.move_to(list, k, i)` | order |

Under-reporting is impossible, since a write through a coarser handle marks more. The original design's `update_if` is gone: a boolean returned by user code could lie and leave the UI stale.

### 14.3 Memo cutoff

A memo whose new value equals its old value does not change. A memo may also return aspects for its own output with `cx.memo_with(f, diff)`, where `diff(&old, &new) -> Aspects`. Its readers then re-run only for the parts they read.

---

## 15. Fine-Grained Models

```
#[derive(Model, PartialEq)]
struct App { title: String, count: u32, tasks: Vec<Task> }

let app = cx.state(App { title: "Tasks".into(), count: 0, tasks: vec![] });

cx[app.title()];               // depends on `title` only
cx[app.count()] += 1;          // changes `count` only
cx[app].tasks.clear();         // the whole value: every aspect
```

A model is ordinary state whose type derives `Model`. The derive adds field projections to its handle, and the node gives each field an aspect. One node holds the whole struct contiguously. A field projection such as `app.title()` is a reference: `&'s Field<App, Title>`, a `#[repr(transparent)]` wrapper of the state, with the field named by its type. It costs no storage, is one word, and can be bound to a local and captured without `move` (§3.7). The reference cast is part of the audited core. `field!(App, title)` builds the same projection without the derive.

A field of a nested struct shares its outer field's aspect. To track a nested struct's fields separately, make it its own state.

---

## 16. Collections

```
let tasks = cx.keyed::<TaskId, Task>();

cx.insert(tasks, id, task);
cx.len(tasks);                                   // structure
for (id, task) in cx.iter(tasks) { .. }          // structure, order, every entry
for (id, done) in cx.iter(tasks.done()) { .. }   // structure, order, `done` of each
cx.retain(tasks, |_, task| !task.done);          // structure, exactly
```

Each entry is its own node, and a `Model` entry has field aspects. A column projection such as `tasks.done()` iterates one field of every entry, so a filter on `done` does not re-run when a title changes.

### 16.1 Entries in rows

```
for_each(tasks, |cx, entry: &Entry<Task>| {
    row_layout()
        .child(checkbox(entry.done()))
        .child(text(entry.title()))
        .child(button("×").on_click(|cx, _| cx.remove(tasks, entry.key())))
})
```

`for_each` gives each row a child scope and an `Entry` handle with the row's lifetime. Reads through it are infallible (`cx[entry]`, `cx[entry.title()]`), and field writes mark only that field.

The row lifetime makes this sound. A removed entry's value stays in its row's storage until the row is disposed at the end of the transaction, so the entry handle never dangles. Within the same transaction it reads the last value. For that reason `remove` returns nothing; to keep the value (for undo), clone it first or use `cx.take_entry(tasks, key) -> Option<T>`, which requires that no row holds the entry.

Outside rows, keys are generation-checked, and `cx.get(tasks, key)` and `cx.get_mut(tasks, key)` return `Option`.

`for_each(memo_of_keys, ..)` renders a filtered or sorted order. `for_each(memo, key_fn, ..)` renders any derived list. Each row gets an `Item` handle to its element, keyed by `key_fn`, and re-runs only when that element changes.

### 16.2 Rendering

`for_each(source, row)` is the one list renderer. Its source decides the rows:

| Source | Rows |
| --- | --- |
| A collection | Every entry, in the collection's order |
| A memo of keys | Those entries, in that order (a filter or a sort) |
| A place holding `Option<K>` | Zero or one row (an editor for the selection) |
| An index group, `by_channel.get(&ch)` | That group's entries, in index order |
| A memo of items, with a key function | One `Item` per element of a derived list |

```
for_each(results, |cx, entry| note_row(cx, entry))
for_each(selected, |cx, entry| editor(cx, entry))     // the selected note, if any
```

Each row gets a child scope and an `&Entry` (or `&Item`) handle with the row's lifetime.

Given an index, `for_each(index, group_view, row_view)` renders every group. Row scopes are keyed by entry across all groups: an entry whose group changes keeps its row, which moves to the other group's element, so its row state survives. The group view receives its group key.

```
for_each(by_column, |cx, column: Column, rows| lane(cx, column, rows), |cx, entry| card(cx, entry))
```

For long lists, `.window(range)` creates rows only for the keys in `range`, a memo usually computed from the container's layout outputs (§11.4). Rows outside it are disposed. There is no separate virtual-list renderer.

`cx.entries(list)` iterates `Entry` handles outside rows. It tracks structure and order, and each field read through an entry tracks that field. Outside rows, keys are generation-checked, and `cx.get(list, key)` and `cx.get_mut(list, key)` return `Option`.

### 16.3 Selection

```
for_each(results, |cx, entry| row().highlighted(|cx| cx.is(selected, &Some(entry.key()))))
```

`cx.is(h, &v)` reads `cx[h] == v`, tracked by value. A write with `set` knows the old and new values, so it re-runs only the readers comparing against either. A change from `a` to `b` re-runs two rows, not every row. An in-place write knows neither, so it re-runs every reader.

---

## 17. Storage and Lifetime

- A scope owns its nodes in stable storage, and destructors run when the scope is disposed.
- A child scope is disposed only through `&mut Cx`. Disposal runs cleanups, unlinks nodes, then frees memory, so no reference into a disposed value can exist.
- The root owns everything for the life of the app. `App::new(|cx| ..)` erases the brand inside the runtime, which hands each event and frame a fresh `&mut Cx` with the same brand. This is part of the audited core.

---

## 18. Errors and Panics

Framework-originated panics do not happen in valid code, with two exceptions that are application bugs: a cycle (§10) and a feedback loop that exceeds the round limit (§11.2). Debug builds panic for both; release builds report through the diagnostics hook and keep running.

Application code may panic:

- On `panic = "abort"` targets (wasm), the program ends.
- With unwinding, a panicking memo keeps its previous value and is marked poisoned. Reads of it report through the diagnostics hook until a later run succeeds. A panic inside a write leaves the node marked changed, which is conservative and correct.

Interior mutability inside a value (`State<Cell<i32>>`) is memory-safe but invisible to change detection.

---

## 19. Safety and Correctness Invariants

| ID | Invariant |
| --- | --- |
| S1 | One permission per root; handles of one root are unusable with another's context. |
| S2 | No handle outlives its scope's storage. |
| S3 | Shared value references live within shared context borrows; mutable ones within exclusive borrows. |
| S4 | A node's value is written only while it is not clean, and only `&mut Cx` makes a node not clean (§6.3). |
| S5 | Memory safety never depends on destructors of guards or user values. |
| S6 | Tracked contexts cannot write or create. |
| R1 | Writes are visible to the next read. |
| R2 | A memo read returns its function applied to the current values. |
| R3 | A subscriber is skipped only if its aspects are disjoint from the write's aspects. |
| R4 | Each memo's sources are exactly what its last run read. |
| R5 | Observers run once per transaction in which their value changed, after all its writes. |
| R6 | Disposed watchers never run. |
| R7 | Every cycle and every round-limit overflow is reported. |

---

## 20. Verification

- **Compile-fail tests (trybuild):**
  - a write while a shared borrow is live;
  - a write through an alias;
  - a write or creation inside a memo;
  - a handle escaping its child scope;
  - cross-root access.
- **Reference model:** property tests compare the engine with an interpreter that recomputes every memo from scratch after each write. The generated cases cover diamonds, switching dependencies, equal results, nested transactions, watcher writes, disposal and collections.
- **Verus:** the type-free scheduler (states, edges, marking, refresh order, delivery queue) and the cell invariant S4.
- **Miri:** the cell type, scope storage and disposal, and unwinding through memos.

---

## 21. Performance

Benchmark scalar reads and writes, in-place vector updates, 10,000 independent and 10,000 shared bindings, deep chains, diamonds, dependency switching, keyed insertion and row mutation, transactions, and root setup and teardown. Compare against Leptos, Dioxus signals, Floem and the current Craft runtime, counting complete propagation through watcher delivery for each.

Targets: no allocation on reads or steady-state writes; one word per handle; node and edge sizes reported in bytes.

---

## 22. Roadmap

1. Cell type, scope storage, root brand; reads, writes, compile-fail suite.
2. Memos: marking, refresh, cutoff, cycles; the reference model.
3. Observers, transactions, rounds; diagnostics.
4. Aspects, models, keyed collections.
5. Resources; UI, layout and accessibility watchers.
6. Verus proofs, Miri, benchmarks, allocation work.

---

## 23. Architectural Decisions

| Decision | Choice |
| --- | --- |
| Reads | `Index`, returning `&T` |
| Writes | `IndexMut` (always a change) and `set` (equality-checked) |
| Memo evaluation | Lazy: push invalidation, pull refresh |
| Computation kinds | One memo; effects and views are watchers |
| Permissions | Two contexts: write-untracked, read-tracked |
| Cycles | Detected at the closing read, reported, never looped |
| Change detection | Aspects from the write path; memo equality cutoff |
| Async | `run` for futures and streams; resources are memos returning futures |
| Storage | Scope-owned, disposed through `&mut Cx` |
| Unsafe | One cell invariant and scope storage, verified |
| Side effects | Watchers with `&mut Cx`, the only side-effect primitive |
| Collections | Keyed nodes; row-scoped entries; column projections; incremental indexes; one `for_each` |

---

## Appendix A. Simulated project

A todo app was written against revision 2 without compiling it. It has a saved list, filters, a remaining count, inline editing, undo, persistence and a window title. The friction it found, and where revision 3 addresses it:

| # | Friction | Resolution |
| --- | --- | --- |
| 1 | A keyless resource still needed `\|_\| ()`. | `spawn` for one-shot work (§3.6). |
| 2 | An observer got the value by reference after it was moved out, so loading cloned every task. | `spawn` hands `then` the output by value. |
| 3 | A filter on `done` re-ran on title edits. | Column projections (§16). |
| 4 | Persistence needed a memo that cloned the list. | `watch(tasks, ..)` reads the collection directly. |
| 5 | Observer callbacks ignored their third argument. | `watch` takes only `&mut Cx`. |
| 6 | Every handle had to be threaded through views. | Kept: a `Copy` struct of handles is plain Rust and easy to follow; implicit context lookup could fail at run time. |
| 7 | `for_each` needed a memo of keys for a filtered order. | Kept as the way to render a derived order. `for_each(tasks, ..)` renders the collection's own order. |
| 8 | Every read of a row's task was fallible. | Row-scoped `Entry` handles (§16.1). |
| 9 | Toggling `done` through `get_mut` re-ran the title binding. | Field writes through the entry. |
| 10 | Clearing done tasks collected keys first. | `retain`. |
| 11 | No way to start async work from an observer. | `spawn`. |

Two frictions remain by design:

- `move` on every closure. Closures outlive the function that builds them and capture handles by value.
- The borrow rule in §3.3. A method call through `cx[h]` cannot read `cx` in its arguments, so the read goes into a `let` first. It is a compile error with a clear fix, never a run-time surprise.

## Appendix B. Second simulated project

A notes app was written against revision 3. It has a search, a sidebar list with selection, tag counts, an editor for the selected note, debounced autosave and a window title.

| # | Friction | Resolution |
| --- | --- | --- |
| 1 | The search read three fields but `cx.iter` subscribed to whole entries. | `cx.entries` with field reads through `Entry` (§16.2). |
| 2 | Cancelling a superseded save needed a hand-kept task handle. | `Task` handles; resources cancel superseded tasks (§3.6). |
| 3 | Every keystroke cloned every note for the save. | The debounce resource waits first; the snapshot is taken once afterwards. |
| 4 | `cx.window()` needed `&mut Cx` while the title was borrowed. | Services take `&Cx` (§3.6.1). |
| 5 | Changing the selection re-ran a memo in every row. | `selector` (§16.3). |
| 6 | A map of tag counts had no keyed rendering. | `for_each(memo, key_fn, ..)` (§16.1). |
| 7 | The editor read and wrote the selected note through `Option`s. | `for_key` (§16.2). |

## Appendix C. Closures without `move`

Revision 4 made handles shared references. In the notes app (Appendix B), every closure that captured only handles drops `move`: the search, the tag counts, the autosave watcher, the window title, the keyboard handler, the row bindings and the editor. Two kinds of closure keep it:

- the `spawn` callbacks, because their futures and outputs are owned;
- closures that capture a key computed outside them.

An intermediate draft added lifted bindings (`count.map(f)`) and action values (`count.update(f)`) so that closures could avoid capturing handles. They became unnecessary once handles were references, and were dropped: one way to write a binding is easier to learn than two.

## Appendix D. Third simulated project

A kanban issue tracker was written against revision 4. It has three columns, drag and drop between them, a live server stream, an "updated 3 min ago" clock, avatars per card, a validated new-issue form, a responsive layout and the selected issue in the URL.

| # | Friction | Resolution |
| --- | --- | --- |
| 1 | A socket's events needed a re-spawn after every message. | `listen` (§9.7). |
| 2 | A ticking clock had the same problem. | `listen(timer::every(..))`. |
| 3 | Moving a card between columns disposed its row and made a new one, losing row state; three memos each scanned every issue. | `for_groups` (§16.3). |
| 4 | No way to read layout results for a responsive layout. | Layout outputs as states, with bounded rounds (§11.4). |
| 5 | URL and selection watchers wrote each other until the round limit; §12.2 promised change-back suppression that states written in place can't provide. | `bind` (§11.5); §12.2 corrected. |
| 6 | A lane's drop handler didn't know its column. | The group view receives its key (§16.3). |
| 7 | Cards with one assignee each fetched the same avatar. | Families (§9.6). |
| 8 | Resetting the form also needed resetting `tried_submit` by hand. | Kept: two lines of plain Rust; a form abstraction belongs in a widget library, not the engine. |

The board used `move` once: the per-column memo captures its `Column`, an owned `Copy` value (§3.7).

## Appendix E. Fourth simulated project and the simplification

A chat client was written against revision 5. It has channels with unread counts, a live socket, optimistic sends, a typing indicator, scroll-to-bottom and a long message list.

| # | Friction | Resolution in revision 6 |
| --- | --- | --- |
| 1 | Each channel's unread memo scanned every message, and a new message re-ran all of them. | `index` (§9.7): counts re-run only for the channel that changed. |
| 2 | The current channel's list re-sorted every message on each arrival. | `index` keeps each group ordered incrementally. |
| 3 | `spawn` and `listen` were two names for one operation. | `run` (§3.6). |
| 4 | Scroll position was written by the app, but layout outputs were read-only. | Scroll offsets are input states bound with `.scroll(offset)` (§11.4). |
| 5 | `virtual_list` was a fourth list renderer. | One `for_each` with `.window(range)` (§16.2). |

Revision 5 had twenty user-facing primitives; revision 6 has twelve operations and one renderer:

| Group | Revision 6 |
| --- | --- |
| Storage | `state` (models are state), `keyed` |
| Derivation | `memo`, `resource`, `family`, `index` |
| Reads | `cx[h]`, `untracked`, `is`, `version` |
| Effects and async | `watch`, `run` |
| Grouping | `transaction` |
| Views | `for_each` |

The chat client against revision 6:

```
let by_channel = cx.index(c.messages, |cx, m| cx[m.channel()], |cx, m| cx[m.at()]);
let unread = cx.family(|cx, ch: &ChannelId| {
    let ch = *ch;
    cx.memo(move |cx| {
        let seen = cx.get(c.read_up_to, ch).copied().unwrap_or(0);
        let keys = &cx[by_channel.get(&ch)];
        keys.len() - keys.partition_point(|&k| cx.get(c.messages, k).is_some_and(|m| m.at <= seen))
    })
});

cx.run(socket.events(), |cx, event| match event {
    Event::Message(id, m) => cx.insert(c.messages, id, m),
    Event::Typing(names) => cx[c.typing] = names,
});

let send = |cx: &mut Cx<'_>| {
    let text = cx.take(c.draft);
    let id = MsgId(clock::now_millis());
    cx.insert(c.messages, id, Message { channel: cx[c.channel], author: me(), text: text.clone(), sent: false, at: clock::now() });
    cx.run(socket.send(text), move |cx, result| match result {
        Ok(()) => { if let Some(m) = cx.get_mut(c.messages, id) { m.sent = true; } }
        Err(_) => cx.remove(c.messages, id),
    });
};

let quiet = cx.resource(|cx| { cx.version(c.draft); timer::sleep(3 * SECOND) });
cx.watch(c.draft, |cx| socket.typing(cx, true));
cx.watch(quiet, |cx| socket.typing(cx, false));

let offset = cx.state(0.0f32);
let list = cx.node_ref();
let arrived = cx.memo(|cx| cx[by_channel.get(&cx[c.channel])].len());
cx.watch(arrived, |cx| {
    if cx[offset] + cx[list.height()] >= cx[list.content_height()] - 4.0 { cx[offset] = f32::MAX; }
});

column()
    .child(row_layout().children(channels().map(|ch| {
        button_row()
            .child(text(name(ch)))
            .child(text(move |cx| cx[unread.get(&ch)].to_string()))
            .highlighted(move |cx| cx.is(c.channel, &ch))
            .on_click(move |cx, _| cx.set(c.channel, ch))
    })))
    .child(column()
        .child(for_each(|cx| by_channel.get(&cx[c.channel]), |cx, m| bubble(cx, m)).window(visible_range(list)))
        .scroll(offset).node_ref(list))
    .child(text(|cx| match cx[c.typing].as_slice() { [] => String::new(), names => format!("{} typing…", names.join(", ")) }))
    .child(text_input(c.draft).on_submit(send))
```

Two things remain open from this pass:

- Watching "whichever group is current" needs a memo (`arrived` above). A watcher's sources are fixed handles, so a source chosen by another state goes through a memo. That costs one memo and reads clearly, so it stays.
- The unread count looks each message up to binary-search it. An index whose order key is readable from the group (`by_channel.group(&ch).order_of(k)`) would avoid the lookup.

## Proved properties

The engine's contract fits in four rules. Each is proved with Verus under `--no-cheating`, over a model of the engine's algorithms (`reactive/verus/check.sh`; `reactive/DESIGN_LOG.md`, entries 34–35):

| Rule | File | Statement |
| --- | --- | --- |
| 1. Reads are consistent | `semantics.rs` | A read returns what recomputing every rule from the current inputs gives, also when what a rule reads depends on values (`read`, `clean_is_from_scratch`). |
| 2. Rules run only when needed | `semantics.rs` | A rule runs on its first read, then only if something it read last time was written, or recomputed to a different value (`run`'s precondition). |
| 3. Nothing is missed | `queue.rs` | A `filter_map` entry whose inputs changed re-runs before its value is read (effects use the same queueing). |
| 4. Async changes reveal together | `holds.rs` | A merged hold commits only when every fetch in every merged part has landed. |

Also proved: write marking keeps "a cell that is not clean has no clean reader" (`scheduler.rs`), and programs written against the ranked wrappers have no cycles (`spec.rs`).

## Appendix F. Fifth simulated project: a mail client on the current engine

A mail client was written against the engine as an app uses it (`reactive/tests/sim_mail.rs`): an `App` with events, folders, a message list filtered per folder, server-side search, a detail pane loading the selected body, per-folder unread counts, a reply draft reset on selection, optimistic mark-as-read, live arrivals, and loading and error boundaries. Its effects paint regions of a "screen", and a scripted session checks what the screen shows at each step. It compiled on the first attempt: no `move`, no lifetimes, one type annotation (`&Keyed<u32, Message>`).

| # | Friction | Resolution |
| --- | --- | --- |
| 1 | The "searching…" spinner never showed: `is_pending(hits)` made its own reader pending, so the spinner's effect was held by the hold it reports. | Fixed. `is_pending` is a probe, as in Solid: its reader re-runs when the verdict changes but is not held (`d23_is_pending_does_not_hold_its_reader`). |
| 2 | Selecting a message held the reply draft and every other reader of `selected` until the body arrived (F-2: the write asked a question). Solid behaves the same; its answer is `latest`, but `latest` was a plain tracked read and joined the hold. | Fixed. `latest` escapes the hold (F-6): the draft reads `cx.latest(selected)` and follows the selection at once (`d22_latest_renders_ahead_of_the_hold`). |
| 3 | A probe notifies on any change of the probed cell, not only of its verdict, so an effect straight over `is_pending` re-applies equal values. | A deviation: put a `derive` in front (it compares). Solid notifies on verdict changes only. |
| 4 | Unread counts per folder have no incremental form: `fold` gives one aggregate, so the counts are a `project` that re-scans every message on each change. | Open. A keyed fold (one aggregate per group key) would make it O(1) per change. |
| 5 | Optimistic mark-as-read is written by hand: write now, start a task, undo on failure. A second click during the request, or a newer server value, is not reconciled. | Open. Solid's `createOptimistic` (an overlay that drops when its action settles) would cover it. |
| 6 | A resource's error does not reach the error boundary by itself: `cx[body]` is `Option<Result<..>>`, and the detail rule maps `Some(Err(e))` to `Err` by hand. | Open, minor. A `cx.answer(res)` returning `Result<Option<&T>, &E>` would let `?` carry it. |
| 7 | Search returns ids, which the list joins against the local collection in its rule; the resource cannot be a collection. | Accepted. The join is a rule; the hold keeps the list consistent. |
| 8 | The paint helper is a closure returning a closure; its `&mut Cx<'_, '_>` parameter needed an annotation. | Accepted: it is ordinary Rust closure inference. |

What held up:
- **One change, held together.** Switching folders holds the badge (which reads the folder) together with the search the folder asked, and reveals both together.
- **Unrelated changes show at once.** New mail updates the badge immediately while a search is in flight, and the list waits for its search.
- **Optimistic writes reveal at once.** The badge drops at once, and is restored when the server refuses.
- **Quiet reloads.** A reload is quiet: no spinner.
- **Errors.** A failing body shows the error boundary's fallback.

