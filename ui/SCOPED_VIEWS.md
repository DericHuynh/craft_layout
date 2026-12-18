# Method-based views

Run the [editor](examples/editor.rs) from `ui/` with the pinned Rust toolchain.

```sh
cargo run --example editor
cargo run --example editor --features inspector
```

The first command drives a headless window, types into a field, hides and
reopens its sidebar, checks the result and writes `target/frames/editor.svg`.
The second also writes `target/editor.html`. Open it locally in a browser.

## Write a component

Import `craft_ui::prelude::*`. Use `#[component]` on a function or method
and return the builder directly. For example, this button disables itself
after the first click.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

#[component]
fn app(cx: &mut Ui) {
    let saved = cx.input(false);
    Button::new(Text::untranslated("Save"))
        .on_click(move |cx| cx[saved] = true)
        .disabled(move |cx| cx[saved])
}
```

The attribute generates the signature `fn app<'b>(cx: &mut Ui<'b>) -> View<'b>`.
It converts the result through `IntoView`, including early returns and
individual `if` and `match` arms. Each arm can return a different builder.
Nested closures keep their own return types. The function still runs in
the caller's scope, with the same arguments and subscriptions.

| Where the view lives | Syntax |
| --- | --- |
| Free function with a context | `#[component] fn app(cx: &mut Ui)` |
| Method in `impl<'b> Editor<'b>` | `#[component] fn content(self, cx: &mut Ui<'b>)` |
| Method that needs no context | `#[component('b)] fn toolbar(self)` |
| Child scope with access to a parent | `#[component] fn row<'c, 'p>(cx: &mut Sub<'c, 'p>)` |
| Function with one named lifetime | `#[component] fn title<'b>(name: Input<'b, String>)` |

When converting an existing view, remove its `-> View<'b>` and final
`.into()`. Keep a plain typed function for helpers that return an
`Element` to be styled further, or that return a closure for the host.

## Give a component a public state interface

Use `#[derive(Component)]` when a struct has one default presentation.
Call its constructor to allocate state and pass the value directly to
`.child()`. The parent can use the child's public signals and methods
before mounting it. A `Derived` signal gives read-only access to computed
state, and private fields keep implementation details inside the component.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

#[derive(Clone, Copy, Scoped, Component)]
struct Counter<'b> {
    count: Input<'b, i32>,
    pub doubled: Derived<'b, i32>,
}

impl<'b> Counter<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        let count = cx.input(0);
        let doubled = cx.derive(move |cx| cx[count] * 2);
        Self { count, doubled }
    }

    fn reset(self, cx: &mut Ui<'b>) {
        cx[self.count] = 0;
    }

    #[component]
    fn view(self, _cx: &mut Ui<'b>) {
        Button::new(Text::untranslated("Increment"))
            .on_click(move |cx| cx[self.count] += 1)
    }
}

#[component]
fn app(cx: &mut Ui) {
    let counter = Counter::new(cx);
    column()
        .child(counter)
        .child(text(move |cx| Text::data(cx[counter.doubled].to_string())))
        .child(Button::new(Text::untranslated("Reset"))
            .on_click(move |cx| counter.reset(cx)))
}
```

`Component` generates `IntoView` and conversion to `View` for a struct
with zero or one scope lifetime. Its default method is
`view(self, cx: &mut Ui<'b>)`, returning any `IntoView<'b>` (an explicit
return type or `#[component]` both work). It does not require
`Copy` or `Scoped`. A struct with no scope lifetime can declare a
generic method such as `fn view<'b>(self, cx: &mut Ui<'b>) -> View<'b>`.

`.child(counter)` and `counter.into_view()` defer the method until
mounting, using the current scope and environment, just as
`view(move |cx| counter.view(cx))` does. A direct call to
`counter.view(cx)` builds immediately. No new reactive scope or
component-wide subscription is introduced by the derive.

Each mount calls the view once. Mounting the same copyable component twice
shares its constructor's signals and creates independent view-local cells
for each mount. Use separate constructors for independent state. As with
other views, local element IDs may need `id_scope` for multiple instances.

For a conditional branch holding state allocated by its parent, use
`show(...).then_with(counter, |_, this| this.into_view())`. The parent-owned
signals survive branch removal, while cells allocated within the branch's
view are disposed. To make all of a component's state branch-local,
construct it in the branch callback itself. Rust prevents handles from
that shorter scope from escaping to the parent.

Run [structured_components](examples/structured_components.rs) with
`cargo run --example structured_components` for a checkout whose two
address forms expose read-only validation signals, and whose parent can
reset the forms through public methods. The gallery's Notebook page also
uses the derive.

## Pass state into a child

```rust
use craft_ui::prelude::*;

#[derive(Clone, Copy, Scoped)]
struct Editor<'b> {
    title: Input<'b, String>,
    visible: Input<'b, bool>,
}

impl<'b> Editor<'b> {
    #[component('b)]
    fn toolbar(self) {
        text_of(move |cx| &cx[self.title])
    }

    #[component]
    fn sidebar(self, cx: &mut Ui<'b>) {
        let expanded = cx.input(true);
        column()
            .child(craft_ui::rx::components::Switch::new(expanded)
                .accessibility_label(Text::untranslated("Show title")))
            .child(show(move |cx| cx[expanded])
                .then_element(move |_| text_of(move |cx| &cx[self.title])))
    }

    #[component]
    fn content(self, cx: &mut Ui<'b>) {
        let hint = cx.input(String::from("Open a document"));
        column()
            .child(self.toolbar())
            .child(show(move |cx| cx[self.visible])
                .then_with(self, |cx, this| this.sidebar(cx))
                .otherwise_element(move |_| text_of(move |cx| &cx[hint])))
    }
}
```

Methods in the same scope call one another directly. A boolean `show`
creates a shorter scope. Its `then_with` and `otherwise_with` callbacks
receive a copy of the state with handles narrowed to that scope. Rust
reserves `self` for the receiver, so use any ordinary binding such as
`this` in a closure. For a row or another existing scope, use
`self.scoped(row.cx, |cx, this| this.sidebar(cx))` or
`self.within().sidebar(row.cx)`.

Derive `Scoped` on a struct with one scope lifetime to pass its state
into shorter-lived views. Only the state that crosses a scope needs it.
The original `Within` and `#[within(skip)]` spellings remain available.

Each field with that lifetime as a direct generic argument calls its own
`within()`.
This works recursively for nested state. Plain fields and references
move directly. Use `#[scoped(skip)]` on a covariant field that already
coerces. Rust checks that every handle outlives its destination.

See the [gallery shell](gallery/src/app.rs) for shared navigation state
and the [tracker](tracker/src/screens/mod.rs) for a screen per route.
The [notebook](gallery/src/pages/notebook.rs) uses methods with one
shared lifetime and keeps its selected note in a keyed child.

## Decide what should survive a change

| Intent | API | What survives |
| --- | --- | --- |
| Edit a property | `style_with`, `text_of`, `Tree::disabled_when`, `rtl_when` | The current element and its state |
| Toggle selection boxes | `Tree::checkboxes_when` | The same rows and treegrid role even when the boxes hide |
| Show a branch | `show(...).then_with(state, ...)` | Parent state. A child starts fresh when shown again |
| Replace a subtree on a key change | `dynamic(key, build)` | The child while its key compares equal |
| Reorder several items | `for_each(...).key(...).row(...)` | Rows whose keys remain present |

For example, `dynamic(move |cx| cx[document_id], |cx, id| editor(cx, id))`
gives each newly opened document fresh local state. Allocate drafts above
the call to keep them across switches. Use an immutable key with consistent
`Ord` and `Eq` implementations.

Callbacks returning an `Element` directly can use `dynamic_element`,
`then_element`, `otherwise_element`, `row_element`, `content_element` and
`footer_element`. The original methods still accept arbitrary views.
The gallery's **Code** panel summarizes the selected configuration.
**Source code** supplies a standalone starter for that component. Copy
it into `ui/examples/demo.rs` and run `cargo run --example demo`.
The gallery builds and mounts these same programs in its library tests.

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
