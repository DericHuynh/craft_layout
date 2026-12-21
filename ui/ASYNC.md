# Async work in a Craft component

| Intent | API | Owner |
|---|---|---|
| Compute from reactive inputs | `cx.derive` | Reactive graph |
| Display a fetched value for a key | `cx.resource`, `cx.resource_cancellable` | Current key and component |
| Load pages | `cx.async_items_cancellable` | Current query and page |
| Display the latest stream item | `cx.stream` | Current key and component |
| Process every stream item | `cx.subscribe` | Subscription handle and component |
| Batch synchronous writes | `cx.transaction(closure)` | Caller |
| Publish writes across awaits | `cx.transaction(staged(...))`, `cx.transaction(try_staged(...))` | Action handle and component |
| Run a one-shot operation | `cx.spawn_task`, `cx.spawn_cancellable` | Task handle and component |

## Derive a value

```rust
let user = cx.derive(move |cx| {
    let id = cx[selected];
    async move { fetch_user(id).await }
});

let name = cx.when_ready(
    move |cx| Some(cx.latest(user)?.name.clone()),
    |_| String::from("…"),
);
```

Read reactive inputs before constructing the future for portable tracking.
With `std`, handle reads through `get` and `with` inside a tracked future
also subscribe during later polls. The output of a derivation implements
`PartialEq` so equal answers can stop propagation. A resource supports
output types without this bound.

Use `latest` and `when_ready` for first reads on every target. The question
mark returns `None` while waiting. A boundary can combine several reads this
way. Directly indexing a raw async cell before its first answer can unwind
on native builds and abort on targets built with `panic = "abort"`.
Use `Result` as the answer type for recoverable errors. `cx.catch` can
map a failed result to a fallback.

## Choose how to replace data

```rust
let results = cx.resource_with_policy(
    move |cx| cx[query].clone(),
    ResourcePolicy::Deferred,
    move |q, cancel| search(q, cancel),
);
```

- `Together` is the default on `resource` and `resource_cancellable`.
  Existing views keep the committed key and answer together. A separate
  activity indicator can update during the request.
- `Deferred` lets an editable query update immediately beside older results.
- `Clear` removes the previous answer when the key changes. Include the
  account or authorization revision in the key for private data. Always
  enforce access to the underlying data independently.

| State | `latest(cx)` | `is_loading(cx)` | `is_pending(cx)` | `is_fetching(cx)` |
|---|---|---|---|---|
| First request or cleared result | None | true | false | true |
| Replacement retaining an answer | Previous | false | true | true |
| Same-key refresh | Previous | false | false | true |
| Answer available | Current | false | false | false |

`loaded(cx)` hides the previous answer while fetching. The existing
`loading(cx)` method still reports any fetch. A reload during a key change
keeps the replacement pending until a result for that key is published.

## Group writes with `cx.transaction`

For synchronous work, the closure can read its own writes. Its return value
comes straight back to the caller. Effects run when the outer batch ends.
Returning an error here still leaves the changes in place.

```rust
let next = cx.transaction(|tx| {
    tx.update(open_count, |n| *n += 1);
    tx.set(selected, next_id);
    tx[open_count]
});
```

For async work, `staged` gives the future an owned write queue. Other
events can use the graph while the future waits. The queue has no reads.
Capture any required snapshot before starting, or use `update` to edit
the latest value when the transaction commits.

```rust
let action = cx.transaction(staged(async move |mut tx| {
    tx.set(selected, next_id);
    let file = load_cached_file(next_id).await;
    tx.set(contents, file);
}));
```

Use `try_staged` for a future returning `Result`. The second closure sees
the outcome and runs in the component that started the transaction.

```rust
let action = cx.transaction(try_staged(
    async move |mut tx| {
        tx.set(selected, next_id);
        let file = read_file(next_id, tx.cancellation()).await?;
        tx.set(contents, file);
        tx.update(open_count, |n| *n += 1);
        Ok::<_, LoadError>(())
    },
    move |cx, result| cx[error] = result.err(),
));
```

Both adapters are in `craft_ui::prelude`. They start the action immediately
and return a handle. A plain closure that returns a future just passes that
future back to the caller. Existing `cx.atomic(start, done)` calls continue
to use the same queue and cancellation mechanism as `try_staged`.

On success, staged writes run in insertion order inside one transaction. Use `tx.write(move |cx| { ... })` for edits to model
fields and collections. `update` reads at commit time, so concurrent
increments compose. Independent actions commit in completion order.
Explicitly cancel an obsolete action with `cx.cancel_action(action)` when
a later request should supersede it.

An error discards staged writes and invokes the completion handler.
Cancellation also skips the handler. Only staged graph edits have rollback
semantics. The framework cannot undo an external write or a panic inside a
commit callback. Use `atomic_with` to set an immediate optimistic overlay
in its synchronous start hook. Resource reloads in the completion handler
keep the overlay visible until reconciliation. Existing `action` and
`start_action` expose ordinary start-hook writes immediately.

## Consume a stream

```rust
let feed = cx.stream(
    move |cx| cx[channel],
    move |channel, cancel| subscribe_to_prices(channel, cancel),
);

let task = cx.subscribe(
    byte_stream,
    move |cx, bytes| cx[buffer].extend(bytes),
    move |cx| cx[connected] = false,
);
```

Both APIs accept `futures_core::Stream`, including producers that require
pinning. A keyed feed clears on replacement, drops the old producer and
retains the final item on EOF. Read `latest(cx)`, `is_loading(cx)` and
`is_closed(cx)`. A stream of `Result<T, E>` can deliver recoverable
errors. Only EOF closes the subscription.

Use `subscribe` when every item matters. Items arrive in order, with one
item per poll. `cx.cancel(task)` and component disposal drop the producer
without calling the EOF handler. The [IDE terminal](ide/src/main.rs)
uses a subscription for its PTY channel.

## Cancellation and scheduling

The first poll runs synchronously. Keep CPU-intensive work and blocking
calls off the UI thread. A superseded request drops its waiter and signals
its cancellation token. Check `is_cancelled()` between work units or
register an abort callback with `on_cancel`. The callback can run
immediately if the owner has already cancelled. Avoid blocking in it.
See [project search](ide/src/palette.rs) for a worker that outlives a waiter.

The scheduler combines duplicate wakes for the same generation. A UI
settle pass shares a 64-entry poll budget across layout iterations.
Remaining work schedules another turn. This bounds the number of queued
polls, not the duration of an individual poll.

Runnable examples are in [UI tests](tests/async_work.rs) and
[core tests](../reactive/planes/tests/async_work.rs).
