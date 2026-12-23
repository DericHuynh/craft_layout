# craft_planes

A reactive graph for Rust. You declare values, rules that compute other
values from them, and effects that act on the results. Change a value and
only what depends on it is computed again.

It was written for craft_ui and works without it: there is no renderer
here, no runtime to start, and nothing global. It is `no_std` with `alloc`.

```rust
use craft_planes::root;

root(|cx| {
    let price = cx.input(20);
    let count = cx.input(2);
    let total = cx.derive(move |cx| cx[price] * cx[count]);
    assert_eq!(cx[total], 40);

    cx[count] = 3;
    assert_eq!(cx[total], 60);
});
```

This page is a tutorial. Every example on it is compiled and run by
`cargo test`. The rustdoc describes each item, and [DESIGN.md](DESIGN.md)
describes how the engine works.

- [Installing](#installing)
- [Cells and rules](#cells-and-rules)
- [Effects and transactions](#effects-and-transactions)
- [Collections](#collections)
- [A cell per key](#a-cell-per-key)
- [Scopes](#scopes)
- [Which context](#which-context)
- [Async](#async)
- [Threads](#threads)
- [Dioxus](#dioxus)
- [When something goes wrong](#when-something-goes-wrong)
- [Features](#features)
- [Speed and memory](#speed-and-memory)
- [Stability](#stability)

## Installing

The crate is not on crates.io yet. Depend on it by path or by git:

```toml
[dependencies]
craft_planes = { git = "https://github.com/DericHuynh/craft_layout", features = ["std"] }
```

It needs Rust 1.100 or later. The feature `std` adds threads, first reads of
very long chains, and reading cells inside a future. See
[Features](#features).

## Cells and rules

Everything lives in a context, `Cx`. `root` makes one and passes it to you.
What you get back from `cx.input` or `cx.derive` is a *handle*: a small
`Copy` value that names a cell. You read a cell by indexing the context with
its handle.

- **An input** holds a value you write: `cx[h] = v`, or `cx[h].push(x)`.
- **A derived cell** holds what its rule gives. The rule runs when the cell is
  read and something it read last time has changed. Otherwise the value is
  the one kept.

```rust
use craft_planes::root;

root(|cx| {
    let dark = cx.input(false);
    let light_name = cx.input("Paper".to_string());
    let dark_name = cx.input("Ink".to_string());
    let theme = cx.derive(move |cx| {
        if cx[dark] { cx[dark_name].clone() } else { cx[light_name].clone() }
    });
    assert_eq!(cx[theme], "Paper");

    // The rule did not read `dark_name`, so this write runs nothing.
    cx[dark_name] = "Night".to_string();
    assert_eq!(cx[theme], "Paper");

    cx[dark] = true;
    assert_eq!(cx[theme], "Night");
});
```

A rule depends on what it read in its last run, whatever branch that took.
You never list dependencies.

A change stops where it makes no difference. If a rule runs again and gives
a value equal to its last, the cells that read it do not run:

```rust
use craft_planes::root;
use std::{cell::Cell, rc::Rc};

root(|cx| {
    let runs = Rc::new(Cell::new(0));
    let items = cx.input(4);
    let any = cx.derive(move |cx| cx[items] > 0);
    let r = runs.clone();
    let label = cx.derive(move |cx| {
        r.set(r.get() + 1);
        if cx[any] { "has items" } else { "empty" }
    });
    assert_eq!(cx[label], "has items");

    cx[items] = 9;
    assert_eq!(cx[label], "has items");
    assert_eq!(runs.get(), 1);
});
```

Three rules to keep:

1. **A rule reads and computes. It does not write cells.** The compiler sees
   to that: a rule gets `&Cx`, and writing needs `&mut Cx`.
2. **A rule must not depend on anything the graph cannot see change**: a
   clock, a file, a `RefCell` it captured. The graph would not know to run
   it again.
3. **`cx[h] = v` counts as a change even if `v` is equal.** Use
   `cx.set(h, v)` to write only if it differs.

To read without depending, use `cx.untracked(h)`, or `cx.untrack(|cx| …)`
for a block. To depend without reading, use `cx.depend_on(h)`.

## Effects and transactions

An effect has two parts. The first computes a value, tracked like a rule. The
second gets that value whenever it changes, and may do anything: draw, log,
save, write other cells.

```rust
use craft_planes::root;
use std::{cell::RefCell, rc::Rc};

root(|cx| {
    let log = Rc::new(RefCell::new(vec![]));
    let first = cx.input("Ada");
    let last = cx.input("Byron");

    let l = log.clone();
    cx.effect(
        move |cx| format!("{} {}", cx[first], cx[last]),
        move |_, name| l.borrow_mut().push(name),
    );
    cx.flush();

    cx.transaction(|cx| {
        cx[first] = "Augusta";
        cx[last] = "King";
        // Reads inside see the writes so far.
        assert_eq!(cx[first], "Augusta");
    });
    assert_eq!(*log.borrow(), ["Ada Byron", "Augusta King"]);
});
```

Effects run when the outermost transaction ends, or at `cx.flush()`. A write
outside a transaction waits for the next flush. An effect never sees half of
a transaction, and effects run in the order they were made.

If effects write what other effects read, the flush goes round again until
nothing is pending. Effects that never settle panic after 64 rounds; see
[`set_round_limit`](#when-something-goes-wrong).

## Collections

`cx.keyed` makes a collection: entries by key, each tracked by itself. A rule
that reads one entry runs again only for that entry.

What you usually want of a collection is something computed from all of it: a
total, a count, the first few in order. Computing it afresh for each change
costs the whole collection. `incremental_iter()` starts a *chain* whose result is
kept up to date by what changed:

```rust
use craft_planes::root;

#[derive(Clone, PartialEq)]
struct Item { shelf: &'static str, price: u32, sold: bool }

root(|cx| {
    let items = cx.keyed::<u32, Item>();
    cx.insert(items, 1, Item { shelf: "tea", price: 5, sold: false });
    cx.insert(items, 2, Item { shelf: "tea", price: 8, sold: false });
    cx.insert(items, 3, Item { shelf: "mugs", price: 12, sold: false });

    let value = items.incremental_iter()
        .filter(|_, _, item| !item.sold)
        .map(|_, _, item| item.price)
        .sum(cx);
    let dearest = items.incremental_iter()
        .sort_by_key(|_, _, item| std::cmp::Reverse(item.price))
        .map(|_, _, item| item.price)
        .take(2)
        .collect(cx);
    let by_shelf = items.incremental_iter()
        .group_by(|_, _, item| item.shelf)
        .count(cx);

    assert_eq!(cx[value], 25);
    assert_eq!(cx[dearest].iter().map(|(_, price)| *price).collect::<Vec<_>>(), [12, 8]);
    assert_eq!(cx.get(by_shelf, &"tea"), Some(&2));

    // One entry changes: its old price comes off the sum, the new one goes on.
    cx.get_mut(items, &2).unwrap().sold = true;
    cx.remove(items, &1);
    assert_eq!(cx[value], 12);
    assert_eq!(cx.get(by_shelf, &"tea"), Some(&1));
});
```

The stages are `map`, `filter`, `filter_map` and `inspect`; ordering is
`sort_by_key`, `sort_by`, `skip`, `take` and `rev`. The results are `sum`,
`count`, `any`, `all`, `min`, `max`, `first`, `last`, `nth`, `position_of`,
`fold`, `reduce`, `product` and `collect`. After `group_by`, `sum`, `count`,
`min`, `max`, `fold`, `reduce` and `collect` give one for each group.

Stages apply in the order they are written, as an `Iterator`'s do:
`filter(p).take(3)` is the first three that `p` holds for, `take(3).filter(p)`
those of the first three that it holds for. But a stage after `take` or `skip`
is run for the other entries too.

A stage may read other cells. When one of those changes, the chain looks at
every entry again.

`cx.iter(items)` goes over the entries in the order they were added. A write
to an entry leaves it where it is, and a key removed and added again comes
last. For another order use `cx.keys_in_order`, which sorts by key, or a
sorted chain.

If each entry's result is expensive or is read by itself, keep it, with
`cx.map(items, |cx, key, value| …)`: a cell per entry.

For a collection computed from other cells, use `cx.project`. For a struct
whose fields change one at a time, derive `Model` and each field is tracked
by itself.

## A cell per key

`cx.family` is a rule with an argument. Each key asked for gets a cell of its
own, made at the first read:

```rust
use craft_planes::root;

root(|cx| {
    let factor = cx.input(10);
    let scaled = cx.family(move |cx, n: &u32| n * cx[factor]);
    assert_eq!(*cx.at(scaled, &3), 30);
    cx[factor] = 100;
    assert_eq!(*cx.at(scaled, &3), 300);

    // Keep only the members something reads.
    cx.forget_when_unread(scaled);
});
```

A family keeps every member it has made. If the keys never stop coming (search
strings, visited pages), call `forget_when_unread`, or drop members yourself
with `forget`.

"Is this row the selected one?" has a shape of its own. With a plain rule,
each change of the selection would run every row. `cx.which` runs two:

```rust
use craft_planes::root;

root(|cx| {
    let selected = cx.input(1);
    let is_selected = cx.which(move |cx| cx[selected]);
    let row_2 = cx.derive(move |cx| if is_selected.is(cx, &2) { "[2]" } else { "2" });
    assert_eq!(cx[row_2], "2");
    cx[selected] = 2;
    assert_eq!(cx[row_2], "[2]");
});
```

## Scopes

What you make lasts as long as the context, unless you make it in a scope. A
scope owns what is made while it is built, including scopes inside it. End it
with `dispose`:

```rust
use craft_planes::root;

root(|cx| {
    let shared = cx.input(1);
    let (dialog, title) = cx.scope(|cx| {
        cx.on_cleanup(|_| println!("closed"));
        cx.derive(move |cx| format!("Step {}", cx[shared]))
    });
    assert_eq!(cx[title], "Step 1");

    cx.dispose(dialog);
    assert!(!cx.is_alive(title));
});
```

Whatever opens and closes many times (a dialog, a row, a connection) should be
a scope. Its memory is used again when it ends. A handle kept past its scope
panics when it is used. It never reads the cell that took its place.

## Which context

All of these are the same engine. They differ in what handles may do.

| You want | Use | Handles |
|---|---|---|
| The simplest thing, or handles kept anywhere | `root(\|cx\| …)`, or `let mut cx: Cx = Cx::new()` to own it | 16 bytes, checked when used |
| Mistakes with scopes to be compile errors, and rules that borrow | `fresh(\|cx\| …)` | 8 bytes, cannot leave their scope |
| One context for the whole process, small handles | `brand!(App)`, `Cx::<Local, App>::new()` | 8 bytes, tied to the type `App` |
| To move the graph between threads | `Cx::<Shared>::new()` | rules and values must be `Send` |
| To read and write from several threads | `SharedCx` | as above, behind a lock |

Start with `root` or `Cx::new()` (Rust needs the type `Cx` said). Move to `fresh` when you want the compiler to
check lifetimes:

```rust,compile_fail
craft_planes::fresh(|cx| {
    let mut kept = None;
    cx.scope(|cx| kept = Some(cx.input(1)));
    // error: the handle would outlive its scope.
    println!("{}", cx[kept.unwrap()]);
});
```

## Async

A rule that returns a future makes an async cell. When what the rule read
changes, the future in flight is dropped and the rule starts again, so an old
answer never replaces a newer one.

The engine starts no threads and brings no runtime. It polls a future when it
is made. After that, call `cx.poll_ready()` when `cx.on_wake` tells you
something is ready.

```rust
use craft_planes::root;
# async fn fetch(id: u32) -> String { format!("user {id}") }

root(|cx| {
    let id = cx.input(1);
    let user = cx.derive(move |cx| {
        let id = cx[id];
        async move { fetch(id).await }
    });
    let shown = cx.when_ready(
        move |cx| cx.latest(user).cloned(),
        |_| "loading".to_string(),
    );
    cx.poll_ready();
    assert_eq!(cx[shown], "user 1");
});
```

`cx.is_pending(user)` tells whether a newer answer is on its way.
`cx.resource` adds reloading, `cx.task` runs a future once, and `cx.action` and
`cx.optimistic` show a result before the server has confirmed it. The
[UI guide](../../ui/ASYNC.md) shows them together.

## Threads

With the feature `std`, a `Cx<Shared>` can compute on several threads:

```rust
use craft_planes::{Cx, Pool, Shared};

let pool = Pool::new(4);
let mut cx = Cx::<Shared>::new();
let seed = cx.input(1u64);
let parts: Vec<_> = (0..1000)
    .map(|n| cx.derive(move |cx| (0..2000).fold(cx[seed] ^ n, |a, i| a.rotate_left(5) ^ i)))
    .collect();
cx.settle_in(&pool);
let sum = parts.iter().fold(0u64, |s, p| s.wrapping_add(cx[*p]));
# let _ = sum;
```

`settle_in` brings every cell up to date. `settle_for(&pool, cells)` does only
what those cells need, and `flush_in(&pool)` what the effects need.

It helps when many cells are out of date at once and do not wait on each
other, or each is slow. It does not help a graph that is a chain, or rules of a
few nanoseconds: these run on the calling thread instead, about as fast as
reading them would have been. [DESIGN.md](DESIGN.md#settling-on-several-threads)
has the numbers.

To send edits from another thread, use `cx.writer()`: it is lock-free, and the
edits apply on the owning thread, at its next flush or `cx.receive()`.

## Dioxus

The feature `dioxus` adds `Store`, which holds a context for Dioxus components.
A component that reads a cell through the store renders again when that cell's
value changes, and not when it is computed again to the same value.

```rust,ignore
let store = use_store();
let count = use_hook(|| store.write(|cx| cx.input(0)));
rsx! {
    button { onclick: move |_| store.write(|cx| cx[count] += 1), "{store.get(count)}" }
}
```

`SyncStore` is the same for contexts shared between threads.

## When something goes wrong

**A rule reads itself**, directly or through others. The read panics and names
the rules on the loop. If your data can form a loop (a spreadsheet, links
between notes), wrap the read in `cx.catch_cycle`, which gives an `Err` instead.

**A handle's cell is gone.** Using it panics. `cx.is_alive(h)` asks first.

**Effects keep setting each other off.** The flush panics after 64 rounds.
`cx.set_round_limit(n)` changes that.

**A rule panics.** The panic goes to whoever read the cell. The graph stays
usable, and the rule runs again at the next read.

**An effect panics.** The others are still delivered. Then the flush panics.
If it was the effect's first part, the next flush runs it again. The second
part has had its value: it runs again when there is another.

**Something runs too often, or not at all.** Turn on the feature
`diagnostics` and ask:

```rust,ignore
let before = cx.checkpoint();
cx.set(items, 6);
cx.flush();
println!("{}", cx.explain_since(badge, before));
```

The report lists what the cell depends on, which of those changed, and where
a change stopped. Name cells for it with `cx.label(h, "cart badge")`. Without
the feature, `cx.dependencies(h)` lists what a cell read.

**Memory grows.** Look for cells made in effects or handlers outside a scope,
and for families over keys without end.

## Features

None is on by default.

| Feature | Adds |
|---|---|
| `std` | `settle`, `Pool`, `SharedCx`, `Writer`; `h.get()` in futures; more stack for the first read of a long chain |
| `diagnostics` | `explain`, `label`, `checkpoint`, and the line that made each cell. Costs memory and time |
| `dioxus` | `Store` and `SyncStore` |
| `hot-reload`, `auto-reload` | Changing rules in a running program ([guide](../../ui/HOT_RELOAD.md)). Development only |
| `compact` | Smaller wasm: no type names in reports |
| `audit`, `oracle` | Checks for the engine's own tests |

Without `std`, and on wasm, the first read of a chain of rules uses the stack
once for each link. A chain of many thousands can overflow it.

## Speed and memory

An input is a slot in a table of its type, a rule a slot in a table of its
closure's type. Making one allocates nothing of its own. Marking what a write
affects goes 64 cells at a time where readers sit side by side.

[DESIGN.md](DESIGN.md#against-dioxus-signals) compares it with Dioxus'
signals and says what the comparison does and does not show. Measure your own
program before choosing by those tables.

## Stability

The crate is at 0.x: a 0.x release may break what the one before it had. The
[changelog](CHANGELOG.md) says what changed and what to do about it.

- **Kept as stable as 0.x allows**: everything in the rustdoc outside the two
  below.
- **May change in any release**: `craft_planes::host`, which is for craft_ui,
  and `craft_planes::hot`.
- **Not public**: what rustdoc hides, and names starting with `__`.

The engine has been used in earnest by craft_ui and its applications, and by
little else.

## How it is tested

Random programs are run against a plain evaluation of the same rules, values
and deliveries compared. The core algorithms are proved in Verus, and the
`unsafe` code runs under Miri. [DESIGN.md](DESIGN.md#checks) lists the tests
and what they leave out, and [the reactive README](../README.md) the proofs.

## License

MIT.
