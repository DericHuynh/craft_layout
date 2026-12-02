# MVVM on craft_reactive: what simulated apps showed

Status: 2026-12-02. A stand-in craft_ui (`src/lib.rs`, about 300 lines: views,
`show`, keyed `each`, a fake element tree, clicks and typing by id) on the
real craft_reactive engine with child scopes, and three apps against it.
Everything compiles and runs (`cargo test`). Every "escape hatch" below is
one the compiler forced, not a guess.

| App | What it exercises |
|---|---|
| `tests/mail.rs` | services (API, session, drafts), login, inbox, message, compose sheet; written twice: **structured** (ViewModels as structs with methods, a Coordinator that owns navigation and makes each screen's ViewModel) and **light** (state in the view's scope, services found by type) |
| `tests/admin.rs` | a navigation stack, a stateful widget in every list row, a service behind a trait faked in tests, state shared across screens, refresh and optimistic rename started from handlers |
| `tests/push.rs` | the Model pushing events to a screen while it is open |

## Answers to the open questions

**Component signature: A (`fn view<'b>(cx: &mut Ui<'b>, ..) -> View<'b>`).**
B (`fn view(cx: &mut Ui)`, adding into the scope) only stays lifetime-free
for components with no parameters. As soon as a component takes a
ViewModel or a coordinator it names `'b` anyway (`vm: &'b InboxVm<'b>`), and
every branch of `show`/`each` returns a view, so B code mixes `cx.add(..)`
with `View::Empty` returns (`light` in `mail.rs`). A reads like a builder
from top to bottom. Keep `Ui<'b>` a single lifetime: it must be its own
type, not an alias of the two-lifetime build context, or method lookup
recurses forever (found here).

**ViewModel: a struct of cells in the screen's scope, with methods.**
`InboxVm::new(cx, deps) -> &'b InboxVm<'b>` makes its cells, rules and
first fetch; views only bind (`cx[vm.loading]`) and call methods
(`vm.toggle_filter(cx)`); methods that write take `&mut Ctx`. Nothing in it
mentions a view, and it is freed with its screen. It needs no separate
"unit": the scope is the unit. It does need a test harness (below).

**Coordinator: owns navigation and screen lifetimes.** Routes or a stack
are cells in the app scope; each screen is a `show` (or a stack entry in
`each`) whose branch makes the screen's ViewModel, so closing a screen
frees it and reopening makes a fresh one (the inbox refetches). State that
outlives screens (the selected user, the outbox toast) lives in the
coordinator. Screens get the coordinator as `&'b Coordinator<'b>` and call
`c.open(cx, id)`; they never touch routes.

**Dependencies: an explicit `Deps` struct borrowed by everything.** Services
are plain Rust, behind traits where tests fake them (`&'d dyn Users`), made
once by the host and passed down as `&'b Deps`. The context-by-type
alternative (`provide`/`use_ctx` in `light`) works, but a missing service is
a run-time panic and dependencies are invisible in signatures.

## Escape hatches found, and what removes each

| # | Hatch | Fix | Status |
|---|---|---|---|
| 1 | A handler or effect gets `&mut Ctx`, not its scope, so it cannot start work the screen owns. Workarounds were an "outbox" cell watched by an effect, a reload counter, and tasks given to the root (which outlive the screen). | `Cx::enter(scope, \|cx\| ..)`: re-enter a live scope from its own handlers; `None` if it ended. | **Added to the engine** (`reactive/src/scope.rs`, test `a_handler_re_enters_its_scope`); all three workarounds deleted. |
| 2 | `show` cannot hand its branch the payload of the condition: `Route::Message(id)` is read again inside the branch. | `show_some(\|cx\| route.as_message(), \|cx, id\| ..)` or a `switch` that matches an enum and gives each arm its fields. | Open (craft_ui API). |
| 3 | A keyed list's row gets its key, not its item; a navigation stack reads its screen untracked and a replaced top keeps its old screen. | Rows receive the item as a cell (`&'b Input<T>`) updated in place, rebuilt only when the key goes. | Open (craft_ui API). |
| 4 | No stream primitive: a screen listening to the Model re-arms one task per event by re-entering its scope. Works and stops with the screen, but each listener writes the loop by hand. | `cx.stream(source, \|cx, item\| ..)`, scope-owned, as the design doc's `run(stream)`. | Open (engine). |
| 5 | `cx.alloc(Vm { a: cx.input(..) })` borrows `cx` twice; every ViewModel constructor makes its cells into locals first. | Accept, or a `#[derive(ViewModel)]` that makes the cells from field initialisers. | Open; minor. |
| 6 | A ViewModel test needs a scope and a writable context, which only an app and its handlers have; the test drove the ViewModel through fake buttons. | `test_scope(\|cx\| ..)` plus `with_ctx(\|cx\| vm.method(cx))` in the test harness. | Open (craft_ui test API); trivial. |
| 7 | `cx.input(Vec::new())` needs `Vec::<T>::new()` when only rules read it. | Rust inference; document. | Accept. |
| 8 | Collections, families and resources are not scope-owned yet, so ViewModels use plain `input`s for lists and hand-written fetches. | Scope-owned `keyed`, `family`, `resource` in the engine (R1's remaining work). | Open (engine). |

## What felt clean

- Handles capture without `move` or clones: `on_click(move |cx| c.open(cx, id))` where `move` is only for the `id`.
- Lifetimes did their job without being in the way: the four mistakes large teams make all failed to compile, keeping a screen's ViewModel in the coordinator, using one row's cell in another, giving a scope handle to a `'static` service callback, capturing a loop id without `move` (examples in the probes).
- Freeing is automatic: 50 open/close cycles leave the element count unchanged; a closed screen's listener stops.
- Optimistic updates with rollback read naturally once handlers can re-enter their scope.

## What felt like bad abstractions

- Relays to get around a missing capability (outbox cell, reload counter): every one disappeared with `enter`. A design that needs them is missing a primitive.
- Context lookup by type for services: hidden dependencies, run-time failure.
- Mixing "add into the scope" with "return a view" (style B with `show`).
- Error text: storing a handle where it outlives its scope reports "`cx` escapes the closure body", naming the context, not the handle. Worth a note in the docs with the fix ("keep it in the scope that made it, or lift it to the parent").

## Redesigns tried (`src/v2.rs`, `tests/mail_v2.rs`)

The structured mail client again, with the same flows and assertions,
plus a refresh button, on three changes:

1. **One context.** Handlers, effects and task completions get their own
   scope's `&mut Ui<'b>` (the runtime re-enters the scope first), not the
   root's. `Ctx`, `enter` and `this()` are gone from user code; a handler
   starts work its screen owns directly (`vm.reload(cx)` from setup and
   from the refresh button alike).
2. **One keyed primitive.** `keyed(items, row)` gives each row its item as
   a cell updated in place; `when` (a branch with a payload: the route's
   message id) and `each` are `keyed` over zero-or-one and many items;
   `show` is `when` over `()`.
3. **A ViewModel is one `model!` cell.** `cx[vm.state.loading()]` tracks
   that field alone; the ViewModel is a `Copy` handle with methods. No
   struct-of-cells, no double borrow.

| | v1 (`mail.rs`, structured) | v2 (`mail_v2.rs`) |
|---|---|---|
| Lines (no comments) | 132 | 98, with a refresh button more |
| Escape hatches | 5 | 0 |
| `enter` / `this` / handle-type aliases | 12 | 0 |

**One rustc limitation found.** A row closure taking two arguments, the
context `&mut Sub<'c, 'b>` and the item `&'c Input<T>`, loses the implied
bound that the parent outlives the row (`'b: 'c`) once it puts a parent
value into the row's view: rustc then asks for `'b: 'static`. Named types,
split lifetimes and turbofish do not help; a closure taking only the context
(as `show`'s) keeps the bound. Rows therefore get one argument,
`Row { cx, item }`, which also reads well: `move |Row { cx, item: m }| ..`.

Verdict: all three are worth adopting; 1 and 2 remove primitives (`enter`,
`this`, `show`/`switch`/`dynamic` as separate kinds) and two of the
original escape hatches; 3 removes the ViewModel boilerplate. Proposals 4
(handlers owned by the engine instead of raw pointers in the graph) and 5
(layout outputs as cells) change craft_ui's kernel and belong in R2.
