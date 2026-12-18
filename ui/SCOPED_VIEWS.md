# Components and scoped views

A component is ordinary Rust code. Build its state in a constructor, expose
the handles or operations its caller needs, and return an element or view.
There is no separate object tree or component lifecycle that reruns the
whole function when a cell changes.

## Functions and methods

A single concrete builder can keep its concrete return type:

```rust
use craft_ui::prelude::*;

#[view]
fn heading(cx: &mut Ui) -> Element {
    let title = cx.input(String::from("Document"));
    text_of(move |cx| &cx[title])
}

fn main() {
    let _ = Harness::component(320.0, 160.0, heading);
}
```

The optional `#[view]` attribute supplies the scope lifetime. When the
return type is omitted, it converts the final expression, match arms and
explicit returns to `View<'b>`. Explicit return types retain their builders. It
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
| Scoped state and methods | `#[view] struct Editor { ... }`, `#[view] impl Editor { ... }` |
| Typed method inside that impl | `fn toolbar(self) -> Button` |
| Convert a method's result into View | `#[view] fn content(self, cx: &mut Ui)` |
| Child context | `#[view] fn row<'c, 'p>(cx: &mut Sub<'c, 'p>)` |

## Structured components

Implement the ordinary `Component` trait to make a value mountable.
Within a `#[view]` impl the shared scope is supplied automatically.
Functions and closures are components too. State created by a constructor
belongs to the constructor's scope, not to some implicit instance.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

#[view]
struct Counter {
    pub count: Input<u32>,
}

#[view]
impl Counter {
    fn new(cx: &mut Ui) -> Self {
        Self { count: cx.input(0) }
    }
}

#[view]
impl Component for Counter {
    fn view(self, _: &mut Ui) -> impl IntoView {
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

No derive is needed. Scoped state automatically implements `Clone` and
`Copy` whenever every field implements the respective trait. Rust checks
the actual field types, including custom concrete types, aliases, generics,
and handles of non-Copy payloads. This does not change the state layout.
An explicit Clone or Copy derive takes precedence; use `#[view(no_derive)]`
when providing custom implementations or implementing Drop. For recursive
state, use an explicit derive where appropriate; a full-field bound on a
recursive type can otherwise require itself.
The macro supplies one shared lifetime for framework types and for custom
scoped aliases written as `YourState<'_>`. In the attributed signatures,
`'_` explicitly selects that lifetime.
Named lifetimes remain available for separate scopes and bounds.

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

## A parent can use the same state in a shorter scope

`Input`, `Derived`, `Keyed`, `Projection`, `Family`, `Writable`,
`Optimistic`, `Which`, and `Entry`
have covariant scope lifetimes. Rust narrows a state struct containing
these handles and ordinary shared references automatically; no narrowing
derive, field attributes or special callback syntax is needed.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

#[view]
struct Editor {
    title: Input<String>,
    visible: Input<bool>,
}

#[view]
impl Editor {
    fn toolbar(self) -> Button {
        Button::new(Text::untranslated("Toggle sidebar"))
            .on_click(move |cx| cx[self.visible] = !cx[self.visible])
    }

    fn sidebar(self, _: &mut Ui) -> Element {
        text_of(move |cx| &cx[self.title])
    }

    fn content(self) -> Element {
        column().child(self.toolbar())
            .child(show(move |cx| cx[self.visible])
                .then_element(move |row| self.sidebar(row.cx)))
    }
}
```

The branch's context has a shorter lifetime than the editor's. Rust
shortens the editor, and the same handles identify the same cells. The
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
views. A concrete control builder such as `Button` exposes control-specific
methods, `Element` is a general UI node builder, and `View` represents any
mountable content. They all implement `IntoView`, so ordinary children can
compose them directly. The gallery's **Code** panel summarizes the selected configuration;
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
