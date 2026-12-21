# Owned transactions

`cx.unified()` opts a local graph or UI handler into the prototype. The
existing `cx.transaction`, `staged`, and `atomic` APIs keep their signatures.

## Choose what a transaction can read

| Use case | Call | Reads | Publication |
|---|---|---|---|
| Immediate work | `cx.unified().transaction(\|tx\| …)` | Live graph, including previous writes and derived values | Effects run at the end of the outer batch |
| Async writes | `cx.unified().transaction(async move \|tx\| …)` | No graph borrow | Queued edits run against current values on success |
| Async decisions based on inputs | `cx.unified().snapshot(a).and(b).transaction(async move \|tx\| …)` | Selected values and private edits across awaits | Validate every selected input, then publish the batch on success |

### Synchronous reads

```rust
struct Summary { count: usize, bytes: usize }

let summary = cx.unified().transaction(|tx| {
    tx.update(count, |n| *n += 1);
    Summary {
        count: tx.get(count),
        bytes: tx.borrow(document).len(),
    }
});
```

Ordinary return values like `Summary` need no equality or cloning traits.
`get` copies a `Copy` value. For existing prototype callers that used
`get` with a string or vector, use `tx.borrow(document)` for a mapped
read guard or `tx.borrow(document).clone()` for an explicit owned copy.
`tx.read(|cx| cx[document].len())` limits the borrow to the callback.

The direct handle stores a stack-local `RefCell<&mut Cx>`. Drop read guards
before writing. Re-entering a mutating callback through the same handle
can panic. Use its `cx` argument for nested graph operations, for example
`tx.write(|cx| cx.insert(files, key, file))`. Returning `Err` from a
synchronous transaction leaves the writes in place.

The compiler uses `Unpin` for automatic direct dispatch. Rust's async
closures produce pinned futures. When a generic return type lacks an
`Unpin` bound, or a value could also be a future, these explicit routes
avoid ambiguity and accept the same handle syntax.

- `cx.unified().sync(|tx| …)` returns **any** type unchanged, including
  pinned values and futures the caller intends to schedule separately.
- `cx.unified().schedule(|tx| …)` schedules a future, including a named
  movable future like `core::future::Ready`.

### Queued writes

```rust
let action = cx.unified().transaction(async move |tx| {
    let delta = load_delta(tx.cancellation()).await;
    tx.update(count, move |n| *n += delta);
});
```

This path keeps `FnOnce` edits until commit. Two increments can therefore
compose even if another task changes the input while the first waits.
`tx.write` also supports arbitrary collection edits. A future returning
`()` yields an action handle. A future returning `Result<T, E>` yields a
receipt. An error discards the queued writes. For immediate error handling
in the same batch, `try_transaction` saves the receipt allocation.

```rust
let action = cx.unified().try_transaction(
    async move |tx| {
        let file = load_file(id, tx.cancellation()).await?;
        tx.set(current, file);
        Ok::<_, LoadError>(())
    },
    move |cx, result| cx[error] = result.err(),
);
```

### Private reads and writes across awaits

```rust
let receipt = cx.unified().snapshot(count).and(title).transaction(
    async move |tx| {
        tx.update(count, |n| *n += 1);
        let name = fetch_name(tx.get(count)).await?;
        tx.set(title, name);
        Ok::<_, LoadError>(tx.borrow(title).len())
    },
);
```

Select the inputs that participate in the decision, including dependencies
that are only read. Each distinct input is cloned at selection. A first
in-place update of an unchanged input clones its value once more to preserve
the original. Repeated reads borrow the private value. A guard on one input
allows updates to a different input. Drop it before writing the same input.

The snapshot supports `Input<T>` values where `T: Clone + PartialEq + 'static`.
It cannot evaluate arbitrary graph derivations on private writes. Reading
an unselected handle is an error. Select owned data whose clone isolates
edits and whose equality reflects changes. Shared interior-mutability
pointers, external effects and panics inside publication have no rollback
guarantee. Validation compares values, so an input changed and restored to
its original value passes. Values unequal to themselves fail validation.

On success, the action validates **all** selected values before publishing
any changes. A differing value yields `SnapshotError::Conflict` and drops
all edits. A returned error yields `SnapshotError::Aborted(error)`.
A snapshot always returns a receipt since even a body returning `()`
can conflict. No retries occur automatically.

Use `receipt.is_pending()` to check for work in flight. `receipt.take()`
delivers the result once and returns `None` while pending, after cancellation
or after a previous take. Dropping a receipt leaves its action running.
`cx.cancel_action(receipt.action)` and scope disposal discard the edits.
Polling a receipt does not create a reactive dependency.

## Release benchmarks

Run in `reactive/planes` with the checkout's Rust toolchain.

```sh
cargo run --locked --release --example transactions
cargo run --locked --release --example transactions -- --reverse
```

The table compares the original context/staged APIs and this revision
in the same binary. Ten runs used one pinned AMD EPYC 9V74 core and Rust
1.100.1, alternating run order. Each run used 2,048 warmups, a separate
1,024-operation allocation pass, then 21 timed batches of 10,000 to
100,000 transactions. Times are medians of per-run median batch means.
Allocation counts include reallocations. Bytes are requested bytes per
transaction, excluding graph setup. The suspension case self-wakes once
and runs the scheduler without external I/O.

| Operation | Original ns | Unified ns | Allocations each | Bytes each |
|---|---:|---:|---:|---:|
| Set | 8.25 | 8.21 | 0 | 0 |
| Update and read | 9.25 | 9.25 | 0 | 0 |
| Derived read and effect | 82.54 | 83.61 | 0 | 0 |
| Ready async commit | 276.86 | 271.47 | 9 | 448 |
| Suspended commit | 355.64 | 344.21 | 11 | 616 |
| Rollback with callback | 218.38 | 214.13 | 10 | 472 |
| Rollback with retained result | 224.00 | 221.43 | 11 | 520 |
| Borrow 16 KiB string and read one byte | 7.63 | 7.71 | 0 | 0 |

Explicitly cloning the string before reading a byte took 214.50 ns and
one 16,384-byte allocation. A two-input snapshot with one suspension,
private read, validation and receipt took 411.56 ns, 12 allocations and
816 bytes. This cost applies only when snapshots are requested.
