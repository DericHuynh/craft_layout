# Scoped lifetimes for craft_ui

> **Historical.** Scoped lifetimes, implemented 2026-11-28; the code is the reference now.

Status: implemented (2026-11-28) and the old `Copy` handles deleted. The
user chose that over the prototype gate. "As built" at the end lists where
the implementation differs from this design.

## Goal

User code borrows instead of cloning. No `Rc`, no `.clone()` of handles, and
no `'static` bound on user closures or values. Using a handle after its
component is gone is a compile error, not a runtime panic.

Today (measured 2026-11-28):

| | count |
|---|---|
| `Rc` uses in `ui/src` | 204 (31 in reactive, 30 in element, 27 in flow) |
| `+ 'static` closure bounds | 94 |
| `.clone()` | 126 (down from 155 after the Copy-handle pass) |
| `Rc<dyn Fn ..>` stored callbacks | about 50 |

Why they exist: the reactive graph and the element graph keep closures and
values after the component function returns. With no lifetime to tie them
to, they must own everything (`'static`), and shared ownership means `Rc` and
clones. Today's `Copy` handles (`RwSignal`, `Prop`, `Stored`) hide the clones,
but a stale handle still panics at run time (`stale()`).

## The rule for `'static`

Allowed only for:

1. Data that really is static: string literals, `include_bytes!` fonts,
   icon paths, theme token tables.
2. Thread-local runtime storage internals, which never reach the public API.

Never allowed as a bound on a user closure, a user value, a component prop
or a future.

## Core idea: a scope lifetime

Every component runs inside a `Scope<'a>`. Everything the component creates
(signals, memos, effects, handlers, tasks, child views) lives exactly as long
as `'a` and may borrow anything that outlives `'a`.

```rust
fn todo_row<'a>(cx: Scope<'a>, todo: &'a Memo<Todo>, toggle: &'a dyn Fn(u32)) -> View<'a> {
    h_flex()
        .child(button().on_click(move |_| toggle(todo.with(|t| t.id)))
            .child(text(move || if todo.with(|t| t.done) { "[x]" } else { "[ ]" })))
        .child(text(move || todo.with(|t| t.title.clone())))   // or text_with(todo, |t| &t.title)
        .view(cx)
}

fn app<'a>(cx: Scope<'a>) -> View<'a> {
    let api: &'a Api = cx.expect_context();         // borrowed from an ancestor, never cloned
    let todos = cx.signal(vec![Todo::new(1, "a")]);  // &'a Signal<Vec<Todo>>
    let draft = cx.signal(String::new());
    let toggle = cx.alloc(move |id| todos.update(|t| t.toggle(id)));  // &'a dyn Fn(u32)
    v_flex()
        .child(text_input(cx, draft).placeholder("New todo"))
        .child(for_each(cx, todos, |t| t.id, move |cx, todo, _| todo_row(cx, todo, toggle)))
        .view(cx)
}
```

All handles are `&'a T`, so they are `Copy` and `move` closures capture them
for free. Nothing is cloned. The borrow checker rejects any handle that
escapes its scope.

### Types

| Type | What it is | Replaces |
|---|---|---|
| `Scope<'a>` | `Copy` token for one owner node. `'a` is invariant (`PhantomData<fn(&'a ()) -> &'a ()>`), so it cannot be widened or narrowed. | `Owner`, `get_owner`, `run_with_owner` |
| `&'a Signal<T>` | Value plus write queue, allocated in the scope. `T: 'a`, with no `Clone`, `PartialEq` or `'static` bound. `get` needs `Clone`; `with` borrows. | `RwSignal<T>`, `signal()` tuple |
| `&'a Memo<T>` | Derived value. `T: PartialEq + 'a`. | `memo`, `Read<T>` |
| `cx.alloc(v) -> &'a T` | Any value, closure or `dyn` object, dropped with the scope. | `Stored<T>`, `store_value`, `Rc` |
| `Prop<'a, T>` | `Static(&'a T)`, `Signal(&'a dyn Reactive<T>)`, `Dynamic(&'a dyn Fn() -> T)`. `Copy`, with no arena slot. | `Prop<T>` over `Stored` |
| `View<'a>`, `Div<'a>` | Builders hold `impl Fn + 'a` handlers. | `View`, `Div` with `Rc<dyn Fn>` |
| `cx.provide(v)` / `cx.use_context::<T>() -> Option<&'a T>` | Borrowed from the nearest ancestor scope. | Clone-out `use_context` |
| `cx.spawn(fut: impl Future + 'a)` | The future borrows scope data and is dropped on dispose. | `spawn_local(+ 'static)` |

### Child scopes

Control flow creates child scopes. Their render closures take a
higher-ranked scope, so a child's handles can't leak into the parent:

```rust
show(cx, move || open.get(), |cx: Scope<'_>| popover_body(cx))
for_each(cx, items, key, |cx: Scope<'_>, item: &Memo<T>, index: &Memo<usize>| row(cx, item))
```

The signature is `render: impl for<'b> Fn(Scope<'b>, ..) -> View<'b> + 'a`.
The child may borrow everything in `'a` (`'a: 'b`), and the parent can't see
anything allocated in `'b`. This replaces every `run_with_owner(owner, ||
root(..))` in `flow.rs`.

The root is `mount(|cx| app(cx))` with `for<'a> FnOnce(Scope<'a>) -> View<'a>`,
so `'a` can't escape `mount`.

## Runtime storage (what replaces the `Rc`s inside)

The verified scheduler (`sched.rs`, proved over the `Store` contract) holds
only ids, states, edges and owners. It does not change. Only `Data` in
`reactive/mod.rs` changes:

| Today | Scoped |
|---|---|
| `value: Option<Rc<dyn Any>>`, cloned out before user code runs | The value lives in the `Signal<T>` cell in the scope arena; the node stores an erased pointer to it. Reads are typed through the handle, with no downcast and no `Any`. |
| `run/apply: Option<Rc<dyn Fn>>`, cloned out before calling | `Box<dyn Fn + 'a>` owned by the scope; the node stores an erased pointer. Taken while running, so re-entry is a no-op, not a second borrow. |
| `cleanups: Vec<Box<dyn FnOnce()>>` | Unchanged, but `'a` instead of `'static`. |
| `contexts: Vec<(TypeId, Rc<dyn Any>)>` | `(TypeId, *const ())` into the providing scope's arena. Lookup still uses the verified `scope::nearest`. |
| `husks` (values kept alive until the flush ends) | Unchanged role: it holds whole disposed arenas until the flush ends. |

The scope arena is a `Vec` of boxed, type-erased allocations, so addresses
are stable. It is not a bump arena: rows dispose out of order, and the
per-div memory budget (<300 B) rules out a chunk per scope.

**Value cells.** A `Signal<T>` holds `UnsafeCell<T>` plus a pending write.
Writes already queue until flush (the current semantics), and a flush never
runs while a `with` closure is active. So committing is the only `&mut T`
access, and it happens with no shared borrow alive. A debug-mode borrow flag
checks this invariant.

### The unsafe boundary, and how it stays sound

Erasing `'a` to store pointers in the thread-local runtime is the only
unsafe code. It's confined to `reactive/scope_arena.rs`. Its invariants:

1. **Order on dispose:** run cleanups, then drop tasks, then unlink nodes
   from the scheduler, then remove elements from the graph, then free the
   arena (deferred to the end of the flush via `husks`).
2. **No node pointer outlives its arena:** after step 3 the scheduler can't
   reach the node, and the free happens only after step 4.
3. **Pending graph commands:** `graph::send` can queue commands while the
   graph is busy. The arena free waits until the command queue is drained.
   Today's deferred flush already has this hook.
4. **Invariant lifetime plus higher-ranked roots:** user code can't name a
   longer `'a`.

Checks:
- Miri runs the reactive and flow test suites. This is required before
  merging.
- A `compile_fail` doctest suite covers escaping a handle from `show`, from
  `for_each` rows, and from `mount`.
- Optional: a Verus model of the dispose order (step 1 before step 5) as a
  `notify_rounds`-style module.

## Element graph and strings

- **Handlers:** element handlers become `impl Fn(&E) + 'a`. They are owned by
  the element's scope and stored in the graph by erased pointer. The element
  is removed before the arena frees (invariant 1).
- **Text:** builders take `impl Into<Cow<'a, str>>`. The graph stores
  `Borrowed(erased &'a str) | Owned(Box<str>)`. A literal, or a string
  borrowed from scope data, is never copied. Reshaping (`reshape_all` after
  `add_font`) reads the source while the element is alive, which is
  guaranteed.
- **Ids, aria labels, hrefs:** the same `Cow<'a, str>` storage, so
  `Rc<str>` goes away. The harness `Target<'a>` already borrows.
- **Fonts and icons:** `add_font(impl Into<Cow<'static, [u8]>>)`. Static
  bytes are borrowed and runtime-loaded bytes are owned, so nothing leaks.
  Fonts are global, so `'static` is correct here (rule 1).

## Async and stores

- **Async values:** `cx.async_memo(move || async move { api.get(..).await })`.
  The future borrows `&'a Api`, with no clone before `async move`.
  Cancelling on dispose already happens; its drop moves to the arena order.
- **Stores:** `cx.store(T) -> &'a Store<T>`. `select` returns
  `&'a Memo<U>`. `SetStore` merges into `&'a Store` (one handle;
  `update`/`set` take `&self`).
- **Actions and optimistic values:** the same pattern, `&'a` handles.

## Costs, stated plainly

- Every component that creates state or takes props has `<'a>` and `cx`.
  Elision covers `fn leaf(cx: Scope<'_>) -> View<'_>`.
- Structs that hold handles need `'a`. App state lives in the root scope and
  is borrowed everywhere, which is what removes the clones.
- Sycamore 0.8 and Leptos 0.4 used this model, and both moved to `'static`
  `Copy` handles. Their reported pain was the lifetime spreading into every
  helper, hard-to-read errors, and storing handles in long-lived structs.
  The mitigations here:
  - Handles are always plain `&'a T`, not custom wrapper types with their
    own lifetimes.
  - One lifetime per component, with no `BoundedScope<'a, 'b>`.
  - Higher-ranked child closures, so users never write `'b`.
  - The `compile_fail` suite doubles as error-message tests.
- Callbacks into the graph go through one more pointer step than today's
  `Rc` clone-and-call. Expected to be neutral; measured in the prototype.

## Staged plan

1. **Prototype** (branch or worktree; nothing on main):
   - `scope_arena.rs`, `Scope<'a>`, `Signal`, `Memo`, `alloc`, context, `show`
     and `for_each`;
   - port `tests/dx_probe.rs`, `TextInput` and `for_each`;
   - run Miri and the `compile_fail` suite.
2. **Gate:** compare the prototype's code against today's for the probe app,
   for clones, `Rc`, `'static`, bytes per div (wasm32) and flush timing.
   The user decides whether to continue.
3. **Port the reactive and async code:** async, stores, actions, optimistic
   values and tasks.
4. **Port views and the graph:** `Div<'a>`, handler storage, `Cow` text and ids.
5. **Port components,** then the wasm demo and the web host.
6. **Re-verify:**
   - the UI proofs (which should be unchanged);
   - the full UI tests and the repaint pixel checks;
   - the smoke suites, then the fuzz suites separately;
   - the wasm `probe_chain`;
   - memory per element.
7. **Remove** `Stored`, `RwSignal`, `Read`, `Owner`, `run_with_owner` and
   `stale()`.

## Open decisions

1. **Old API during migration:** delete it at step 7 (recommended), or keep
   the `'static` `Copy` handles as an `rc` compatibility feature.
2. **`Signal::get` for non-`Clone` T:** have only `with` (recommended:
   `get` is available only when `T: Clone`), or `get` via `Copy` only.
3. **Equality:** signals with no equality check (Solid 2.0 `equals: false`
   style) by default and an opt-in `.dedup()`, or keep `PartialEq` dedup
   on signals as today (recommended: memos dedup, signals always notify).

## As built

The design holds. These parts changed when it was implemented:

- **Two lifetimes, one name.**
  - A child closure needs to know `'a: 'b` to use the parent's handles,
    and higher-ranked closures can't state it. So the scope type is
    `Scope<'b, 'p>`, which is covariant in `'p`, with the bound implied by
    its type.
  - Components write the alias `Cx<'a> = Scope<'a, 'a>`. Child closures
    receive `Scope<'b, 'a>`, which coerces to `Cx<'b>`. Users never write
    the second lifetime.
  - Escaping a child's handle into the parent is a borrow error (E0521).
    It is pinned by `compile_fail` doctests in `reactive`.
- **Child content returns `View<'b>`.** A higher-ranked closure can't return
  `impl IntoView<'b>`, so `show`, `for_each` and the others take
  `|cx| ... .into_view()`.
- **Builders that need state make it at mount.**
  - `scoped(|cx| ..)` runs when the view mounts, in the scope it mounts
    into. Every stateful component's `into_view` uses it:
    `let props = cx.alloc(props)` shares the props across its closures.
  - `virtual_list` returns a `VirtualList` builder.
  - `.tooltip(..)` is a child view that follows its parent's hover state.
  - `container_query` reads the element's own bounds.
- **`Scope::nest(outer)`** turns a child scope of a component's own scope
  into one under the component's caller. A component needs this when it
  passes its child scope to content built by the caller (`Popover`).
- **Equality is Solid 2.0's.**
  - Solid's signals and memos default to `===`. Here the default is
    `PartialEq`, and `Equals::Never` is `equals: false`.
  - The check runs when you write, against the latest write. `set_with`
    sees the latest pending write.
- **Stores edit in place.** `Store::update` queues edits and applies them
  to the value at the flush, so `T: Clone` is not needed.
- **The host bridge.**
  - State written from outside any scope (exported `extern "C"`
    functions, a socket, a benchmark driver) uses `HostSignal<T>`. The
    host owns it and dropping it disposes it.
  - Views read it through `HostReader<T>`, which gives `None` once the
    host signal is dropped. This is the one run-time-checked handle, and
    it is meant only for this boundary.
- **Internal signals.** Element state and bounds, scroll offsets, the
  clock, the theme and boundary state are `RawSignal`s owned by the
  runtime. The graph now disposes them when an element or graph goes;
  before, they leaked.
- **Arena entries are raw pointers.** An entry is held as the pointer
  `Box::into_raw` gave, never as a moved `Box`. Moving a `Box` asserts
  uniqueness and invalidated the references the scope had handed out;
  Miri reported it under Stacked Borrows.
- **Element text.** The graph stores text, ids, groups and aria strings as
  `ElementText`, which holds owned text or an erased borrow. It is
  crate-private, and the borrow leaves the graph only as a `&str`
  borrowed from the graph. Dynamic text closures produce it directly, so
  `TextSource`, `Div` and `View` stay covariant.

### Results

- **Clones in `ui/src`:** 155 to 65. The 65 that remain are internal paint
  data.
- **`Rc`:** 204 to 47, all internal shared immutable data: styles, glyph
  caches, the theme, paint ops.
- **`'static` bounds on user closures:** 94 to 0. What remains is
  context type keys (`TypeId`) and `'static` value types for
  runtime-owned signals.
- **Memory per element (native):** 271.6 bytes per empty div, the same as
  before. Styled divs and text are unchanged within 1 byte.
- **wasm demo:** 7.8 KB smaller (1,886,435 bytes against 1,894,242).
- **Tests:** every UI suite passes, including repaint's pixel-exact
  frames, plus new tests for hazards, host signals and freeing a dropped
  window.
- **Proofs:** the UI Verus root verifies 395 items with `--no-cheating`.
  The scheduler core is unchanged.
