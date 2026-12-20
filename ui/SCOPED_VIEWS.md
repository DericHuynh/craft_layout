# Components and scoped views

A component is ordinary Rust code. Build its state in a constructor, expose
the handles or operations its caller needs, and return an element or view.
There is no separate object tree or component lifecycle that reruns the
whole function when a cell changes.

## Functions and methods

A single concrete builder needs no attribute:

```rust
use craft_ui::prelude::*;

fn heading<'b>(cx: &mut Ui<'b>) -> Element<'b> {
    let title = cx.input(String::from("Document"));
    text_of(move |cx| &cx[title])
}

fn main() {
    let _ = Harness::component(320.0, 160.0, heading);
}
```

The optional `#[view]` attribute supplies the scope lifetime and converts
the final expression, match arms and explicit returns to `View<'b>`. It
does not create a new scope or add reactive work. It is useful for a root
function or one whose branches return different kinds of builders:

```rust
use craft_ui::prelude::*;

#[view]
fn app(cx: &mut Ui) {
    let title = cx.input(String::from("Document"));
    text_of(move |cx| &cx[title])
}
```

| Location | Attribute spelling |
| --- | --- |
| Free function with a context | `#[view] fn app(cx: &mut Ui)` |
| Method in `impl<'b> Editor<'b>` | `#[view] fn content(self, cx: &mut Ui<'b>)` |
| Method without a context | `#[view('b)] fn toolbar(self)` |
| Child context | `#[view] fn row<'c, 'p>(cx: &mut Sub<'c, 'p>)` |

The scope in `&mut Ui<'b>` can outlive the temporary mutable borrow. A
method returning `View<'b>` leaves the caller free to borrow the same
context again while the view is live. Use Rust's normal lifetime elision
for temporary borrows and inferred local variables.

### Migrating from inferred state lifetimes

Remove `#[view]` from structs, impl blocks and functions with an explicit
result type. Declare the scope once per struct and impl, as below. Write
`Input<'b, T>` on stored handles and `&mut Ui<'b>` on methods that use
that scope. For a typed callback that captures a handle, use
`move |cx: &Ctx<'b>| ...`. Ordinary Rust lifetime elision applies to
unrelated references. Remove `#[view(no_derive)]` from manually implemented
types.

## Structured components

Implement the ordinary `Component<'b>` trait to make a value mountable.
Functions and closures are components too. State created by a constructor
belongs to the constructor's scope, not to some implicit instance.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

#[derive(Clone, Copy)]
struct Counter<'b> {
    pub count: Input<'b, u32>,
}

impl<'b> Counter<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        Self { count: cx.input(0) }
    }
}

impl<'b> Component<'b> for Counter<'b> {
    fn view(self, _: &mut Ui<'b>) -> impl IntoView<'b> {
        Button::new(Text::untranslated("Increment"))
            .on_click(move |cx| cx[self.count] += 1)
    }
}

#[view]
fn app(cx: &mut Ui) {
    let counter = Counter::new(cx);
    column()
        .child(counter)
        .child(text(move |cx| Text::data(cx[counter.count].to_string())))
}
```

Use `#[derive(Clone, Copy)]` for ordinary state made of handles. For a
generic struct such as `RowState<'b, T>` holding an `Input<'b, T>`, Rust's
built-in derives can require `T: Clone + Copy`. The optional
`#[derive(ViewState)]` checks the field types directly so the handle can
be copied even when its payload cannot. Use ordinary derives on recursive
state. State with a destructor cannot implement Copy.

The parent can read, write or derive from exposed
handles even when a child's view is hidden. Keep writable handles private
and expose `Derived` handles or methods when callers should not write.
Conversion of a component to a view defers its `view` method until mounting
so it sees the mounting environment. It creates no extra reactive scope.
The component need not be `Copy`; copyable state is convenient for using
several methods and callbacks.

`IntoView` is implemented automatically for anything convertible into
`View` by Rust's `From`/`Into`. Implement `From<T> for View<'b>` for a
pure custom conversion, or `Component<'b>` if building needs the context.
Tuples, arrays, vectors and options of view values convert directly.

### Building controls in the kit

Every mountable kit builder implements `Component`, from `Separator` and
`Card` to `Table` and `TextInput`. The same applies to `KeyedVirtualList`,
`Access`, `Show` and `Switch` in `rx`. Use the same `.child(control)` syntax
for them as for your own components. The blanket `From<C> for View` handles conversion,
so a generic helper that needs a mountable control can take
`impl Component<'b> + 'b`. A helper that accepts arbitrary children,
including text and layout elements, should take `impl IntoView<'b>`.

Keep a control's model bindings on the builder. Resolve them and read
inherited settings in `Component::view`, where the mounting context is
available. Return the root element directly when possible. A second
`rx::view` around the body would add another deferred call. Introduce
a provider when descendants need a different environment, as fieldsets
do for disabled and read-only controls.

For builders that already have everything they need, override
`Component::into_component_view` to construct the view directly and call
it from `view`. This avoids allocating a callback and lets a row template
inspect the elements once and share them across rows. A `Separator` always
takes this path. A `Kbd` or `Tag` with an explicit `.with_size(...)` can
also build immediately. Without an explicit size they wait for the
mounting context to read the inherited control size. Keep the default
conversion whenever the component needs its mounting scope.

The grid illustrates scope ownership. The caller owns the keyed rows,
selection and sort handles. A mounted grid owns its navigation state,
and opening a cell creates a temporary editor with its own draft.
See `tests/kit_components.rs` for the builder type checks, remounting,
inherited sizes, and row template sharing.
Run `CRAFT_THREADS=1 cargo run --release --example bench_component_mount -- 51`
from `ui/` to measure grid, form and dashboard construction. The CSV gives warm
mount time, cumulative time through first paint and requested allocations
for the complete operation. Each timed iteration has a separate counting
iteration.

## A parent can use the same state in a shorter scope

`Input`, `Derived`, `Keyed`, `Projection`, `Family`, `Writable`,
`Optimistic`, `Which`, and `Entry`
have covariant scope lifetimes. Rust narrows a state struct containing
these handles and ordinary shared references automatically; no narrowing
derive, field attributes or special callback syntax is needed.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

#[derive(Clone, Copy)]
struct Editor<'b> {
    title: Input<'b, String>,
    visible: Input<'b, bool>,
}

impl<'b> Editor<'b> {
    fn toolbar(self) -> Button<'b> {
        Button::new(Text::untranslated("Toggle sidebar"))
            .on_click(move |cx| cx[self.visible] = !cx[self.visible])
    }

    fn sidebar(self) -> Element<'b> {
        text_of(move |cx| &cx[self.title])
    }

    fn content(self) -> Element<'b> {
        column().child(self.toolbar())
            .child(show(move |cx| cx[self.visible])
                .then(move |_| self.sidebar().into()))
    }
}
```

The branch has a shorter lifetime than the editor. Rust can shorten
the captured state to that lifetime, and the same handles identify the same cells. The
child's own cells are allocated and cleaned up with the branch. A child
still cannot pass its handles into a longer-lived parent. Contexts,
scope tokens, and value types inside writable handles remain invariant.
Low-level branded handles and wrappers that are invariant can still be
used from a child context through their `Under` bound or an explicit
`within()` conversion where provided. Generated model cells have `within()` for
whole-model narrowing, including nested fields.

## Choose a lifetime deliberately

| API | Lifetime and update behaviour |
| --- | --- |
| `cx.input`, `cx.derive` | Owned by the calling scope |
| `.child(component)` | Builds in the mounting scope |
| `show(...).then(move |row| ...)` | Fresh child scope each time shown |
| `dynamic(key, build)` | A changed key disposes and replaces the old scope |
| `for_each(...).row(...)` | Stable rows retain state by key |
| `.style_with`, `text` | A property rule tracks the cells it reads |

Keep stable state above conditional regions. Use bindings for property
changes, not dynamic replacement. Run `cargo run --example editor --features
inspector` from `ui/` and open `target/editor.html` to inspect real reads
and work. Run `cargo run --example structured_components` for parent-owned
form state and read-only validation across remounts. The gallery includes
live examples and runnable starter code.

See the [gallery shell](gallery/src/app.rs) for shared navigation state,
the [tracker](tracker/src/screens/mod.rs) for a screen per route, and the
[notebook](gallery/src/pages/notebook.rs) for nested model handles.

Callbacks returning a concrete `Element` can use `dynamic_element`,
`then_element`, `otherwise_element`, `row_element`, `content_element` and
`footer_element`. The corresponding view-returning methods accept erased
views. The gallery's **Code** panel summarizes the selected configuration;
**Source code** supplies a standalone starter. Copy it into
`ui/examples/demo.rs` and run `cargo run --example demo`. The gallery
builds and mounts these same programs in its library tests.

## Inspect a frame

With the `inspector` feature enabled, create a `Harness::instrumented`
window. Call `frame()` and `work()` before the interaction to establish
the paint baseline and reset the counters. Then drive the interaction
and save `window.inspector_html()`. Exporting advances the frame.

- Select an element from the tree or click its box. For overlapping boxes
  the preview chooses the last matching element in tree order. The list
  lets you select the others.
- The report shows source locations, layout, style layers, resolved text,
  binding runs and direct reads. Select a **Readers of** button to see
  which other elements read the same cell. Cell coordinates are local to
  the snapshot and can be reused. Run counts cover each binding's lifetime.
- **Show paint damage** overlays the frame's damage and composite rectangles.
  Work totals count layout evaluations, painted elements and reused paint
  since the last `work()` call.

The inspector records ordinary element bindings, borrowed text and style
transitions. It does not trace every transitive computation or shared
template site. The HTML contains application text and source paths.
