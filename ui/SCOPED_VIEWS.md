# Components and scoped views

A component is ordinary Rust code. Build its state in a constructor, expose
the handles or operations its caller needs, and return an element or view.
There is no separate object tree or component lifecycle that reruns the
whole function when a cell changes.

See [the gallery migration guide](docs/gallery-dx.md) for a shell built with shared controls, and [testing components](TESTING.md) for interaction contracts and test matrices.

See [async work in a component](ASYNC.md) for keyed resources, cancellation, atomic mutations and streams.

The [print quote example](examples/first_use_app.rs) combines a structured
model with keyboard tests on phone and desktop. Run it headlessly with
`cargo test --example first_use_app`. In an application outside this crate,
enable `craft_ui = { path = "../ui", features = ["tailwind"] }` to use
builders such as `.p_4()` and `.gap_2()`. Adjust the path to your checkout.
The example target gets this feature from the development dependencies.

For a standalone desktop example, try the [House Lights box office](examples/house_lights).
It combines computed cart fields, live totals, and a searchable guest list.
The [hot reload guide](HOT_RELOAD.md) shows which edits take effect while
the window is open.

## Find a control by its role

Import builders from `craft_ui::rx::components` and shared traits from
`craft_ui::prelude::*`. The [control guide](src/rx/components/mod.rs)
maps common builders to their accessible roles and `TestApp` queries.
Use the same message for the control and the query across translations.

A `ButtonGroup` with `.selected(page)` offers a single choice. Even though
each option uses a `Button` builder, it acts as a radio. This example can
go in a Rust integration test.

```rust
use craft_ui::{prelude::*, rx::components::{Button, ButtonGroup}};

#[messages]
enum Msg {
    #[text("Orders")] Orders,
    #[text("Production")] Production,
}

#[ui_test]
fn change_page(app: &mut TestApp) {
    app.mount(|cx| {
        let page = cx.input(0usize);
        ButtonGroup::new()
            .selected(page)
            .option(0, Button::new(Msg::Orders))
            .option(1, Button::new(Msg::Production))
            .into()
    });
    app.radio(Msg::Production).click().expect_state(State::Checked, true);
    app.radio(Msg::Orders).expect_state(State::Checked, false);
}
```

For multiple choices, `.selected_all(values)` keeps each option a toggle
button. Use `app.button(name)`. For a `Select`, open the trigger with
`app.combobox(name).click()`, then choose a row with
`app.control(Role::Option, item).click()`. Adding `.search()` to a
`TextInput` changes its lookup from `app.text_input(name)` to
`app.searchbox(name)`. Use `.expect_value(...)` for a field and
`.expect_text(...)` for rendered text.

Attach Enter to the input inside a field. A form can share its submit
handler with a button. The same test can exercise both paths with
`app.text_input(Msg::Guest).press(Key::Enter)` and `app.button(Msg::Reserve).click()`.

```rust
Field::new(Msg::Guest, TextInput::new(draft).on_submit(move |cx| reserve(cx)))
    .required()
```

Run `cargo test --test test_controls` from `ui` for the
[interaction examples](tests/test_controls.rs). The [studio queue](examples/studio_queue.rs)
uses these same controls across order entry, filtering and production.

## Keep details in sync with a filtered table

The [studio queue](examples/studio_queue.rs) keeps a selected order ID even
when a search temporarily hides that order. Both the table and its details
use the same query. The details reappear when the filter clears.

```rust
let shown = cx.filter(orders, move |cx, order| order.stage == cx[stage]);
let picked = cx.derive(move |cx| shown.get(cx, &cx[selected]?).cloned());
let table = Table::new(shown)
    .selection(selected)
    .behavior(Behavior::Replace)
    .disallow_empty();
```

`shown.get(cx, &id)` borrows a visible value. Use `shown.contains_key(cx, &id)`
when visibility alone matters. Changing a row's sort position leaves that
membership check alone. Both lookups reuse the query's maintained index.

Use `.selected(key)` when a table's single selection should follow its
keyboard cursor to a nearby row as results change. Use `.selection(key)`
for an independent selection. Import `Behavior` from `craft_ui::rx::collection`
for the replace-on-click behavior above.

## Structured models and two-way bindings

Run `cargo run --example model_bindings` from `ui` for a [working search form](examples/model_bindings.rs). The prelude exports both the `Model` derive and the `ModelHandle` type. Start with plain owned data and mark nested models with `#[model]`.

```rust
use craft_ui::{prelude::*, rx::components::{Checkbox, TextInput}};

#[derive(Model, Default)]
struct Search {
    query: String,
    match_case: bool,
}

#[derive(Model, Default)]
struct Workspace {
    #[model]
    search: Search,
}

#[view]
fn form(cx: &mut Ui) {
    let state = cx.model(Workspace::default());
    column()
        .child(TextInput::new(state.search.query))
        .child(Checkbox::new(state.search.match_case))
}
```

Pass a handle such as `state.search.query` to a control. Read or write the value with `cx[state.search.query]`. A rule reading that field ignores edits to `match_case`. A rule reading `cx[state.search]` follows both fields. Replacing `cx[state.search]` resets both controls. An `.on_change(...)` listener hears the control's edits and stays quiet on that programmatic reset.

| What you need | API |
|---|---|
| One value owned by this control | `TextInput::new("start")` |
| One independent shared value | `let query = cx.input(String::new())` |
| Field handles for a record | `let state = cx.model(Workspace::default())` |
| Share many handles across closures by reference | `let state = cx.model_ref(Workspace::default())` |
| Accept a model or nested model in a `#[view]` | `fn search_form(search: Bind<Search>)` |
| Name those handles in a function signature | `&'b ModelHandle<'b, Workspace>` |
| Name nested handles | `&'b ModelHandle<'b, Search, Workspace>` |
| Bind a keyed record | `cx.cells_of(records, &id)` or `cx.cells(row.item)` for an entry |
| Observe a secondary value | `picker.open(state.open.observed(handler))` |

A `Vec<T>` field tracks the vector as a unit. For independently editable records, keep an ordered list of IDs and a keyed collection. Insert before reading and remove the corresponding row when its key disappears. Reading fields of a missing entry panics.

```rust
let records = cx.keyed::<u64, Search>();
cx.insert(records, 7, Search::default());
let search = cx.cells_of(records, &7);
let input = TextInput::new(search.query);
```

Models are named-field structs without generic parameters and must own their data or use static references. Keep window-scoped resources such as focus handles outside the model. A scoped `cx.keyed()` can hold these resources for the same IDs. The [IDE workspace](ide/src/main.rs) uses this arrangement for document buffers and split panes.

### Nested models, defaults and computed properties

Inside an inline module annotated with `#[models]`, a field whose type is
the name of another model defined in that module gets nested field handles.
Use `#[model]` explicitly for aliases and types from other modules. Use
`ModelDefault` in place of Rust's `Default` derive when some fields need
initial values. The remaining fields use their regular defaults.

```rust
use craft_ui::{prelude::*, rx::components::Checkbox};

#[models]
mod state {
    use super::*;

    #[derive(Model, ModelDefault)]
    pub struct Panel {
        #[initial(272.0)]
        pub width: f32,
        pub hidden: bool,
    }

    #[computed]
    impl Panel {
        pub fn width_text(&self) -> Text {
            Text::data(self.width.to_string())
        }
    }

    #[derive(Model, Default)]
    pub struct App {
        pub panel: Panel,
        pub open: bool,
    }
}

#[view]
fn panel(nav: Bind<state::Panel>) {
    column()
        .child(text(nav.width_text()))
        .child(Checkbox::new(nav.hidden.inverted()))
}

#[view]
fn app(cx: &mut Ui) {
    let state = cx.model(state::App { open: true, ..Default::default() });
    show(state.open.read()).then(move |_| panel(state.panel))
}
```

The same `panel` function accepts a root `Panel`. In a `#[view]`
signature `Bind<T>` infers the root model and borrows the handles for the
scope of the result. Rust checks that the source outlives this scope. Use
`ModelHandle<'b, T, Root>` outside views when naming the root explicitly.

`#[computed]` goes on a separate inherent impl of pure `&self` methods
returning owned values. On a plain `Panel`, `width_text()` returns a
`Text`. On a mounted panel, the method returns a rule suitable for
`text(...)`, `.title_with(...)`, or `cx.derive(...)`. Direct field reads
subscribe to individual fields. Calls to other computed methods in the
same impl share that tracking, including nested calls and short-circuit
branches. For example, `self.copies * self.unit_price()` follows the price
fields actually read by `unit_price`. Passing the whole model or calling an
ordinary Rust method on it subscribes to the whole value. Keep field reads
outside macros that use custom input syntax.

| Adapt a field | Use |
|---|---|
| Read as a property rule | `show(state.open.read())` |
| Read with a conversion | `state.query.project(String::is_empty)` |
| Combine flags with short-circuit reads | `button.disabled(state.saving.or(state.read_only))` |
| Require both flags | `show(state.ready.and(state.open))` |
| Edit an inverted flag | `Checkbox::new(state.hidden.inverted())` |
| Convert in both directions | `state.opacity.map_both(\|v\| v * 100., \|v\| v / 100.)` |
| Offer an optional selection, refusing a clear | `state.selection.optional()` |

`map_both` and `inverted` use the existing split-binding machinery.
`.observed(...)` on the resulting binding reports the value in display
units. For a non-copyable lens or entry, borrow its handle first. See
[the integration tests](tests/model_dx.rs) for remounts, observer timing
and dependency checks.

### Share navigation state across controls

The [gallery shell](gallery/src/app.rs) binds the sidebar and both navigation
triggers to the same field. A drawer dismissal writes that field too. Keep
the preferred desktop width in its own field so collapsing to a 56 px rail
leaves the width intact.

```rust
use craft_ui::{prelude::*, rx::components::{Sidebar, SidebarGroup, SidebarTrigger}};

#[derive(Clone, PartialEq, Model)]
struct Navigation {
    rail: bool,
    width: f32,
}

#[view]
fn workspace<'b>(cx: &mut Ui<'b>, pages: SidebarGroup<'b>) {
    let nav = cx.model(Navigation { rail: false, width: 256.0 });
    row().size_full()
        .child(Sidebar::new()
            .rail(nav.rail)
            .resizable(nav.width)
            .overlay_below(700.0)
            .group(pages))
        .child(SidebarTrigger::new(nav.rail))
}
```

Use `.resizable(256.0)` for local width or pass
`nav.width.observed(move |_, &width| …)` to record user changes. The
resize handle accepts arrows, Shift with an arrow for one pixel, and Home
and End for the limits. A read-only collapse rule still uses
`.collapsed(move |cx| …)` with `.on_dismiss(…)` for the app's dismissal policy.

Use `#[view] fn menu(nav: Bind<Navigation>)` for a conditional child.
For a helper with an explicit `ModelHandle<'_, Navigation>` parameter,
`nav.within()` shortens the borrow to the child scope with the same backing fields.

### Compose a responsive shell

`AppShell` puts navigation, scrolling content and an optional inspector
between a header and footer. Give it an existing `Toasts` queue with
`.toaster(queue)` to keep notifications outside the scrolling pane.

```rust
use craft_ui::{prelude::*, rx::components::{AppShell, Header, ScrollArea, Split}};

#[view]
fn files(cx: &mut Ui) {
    let panes = cx.input(Vec::<f32>::new());
    AppShell::new()
        .header(Header::new().title(Text::untranslated("Workspace")).mobile_only())
        .content(Split::horizontal()
            .sizes(panes)
            .panel(column().width(272.).constrain(120.0..=320.0)
                .child(label(Text::untranslated("Files"))))
            .panel(ScrollArea::new(column().max_width(1120.)
                .child(label(Text::untranslated("Select a file"))))))
}
```

Use `.below(700, |s| s.width(56.))` to change a style on the same
mounted control. The built-in ranges use logical window pixels.
`.mobile(...)` applies below 700, `.tablet(...)` from 700 to below 1024,
and `.desktop(...)` from 1024 onward. To change which views mount instead,
pass the boolean from `cx.window_below(700)` to a visibility rule.

In a row or column, `.fixed(48.)` sets a fixed main-axis size and
`.fill_remaining()` receives one share of the leftover space. Use
`.weight(2.)` for two shares. A `Split` uses its own divider model.
The pane's initial pixel size and bounds transfer to that model so
the child can fill the pane as it resizes. Wrap a child explicitly in
`ResizablePanel::new(child)` to keep its own size inside the pane.
See [layout tests](tests/layout_dx.rs) for resizing and focus examples.

### Secondary bindings

`CodeEditor::new(page.text).caret(page.caret).replacements(page.edits)` binds a string, a UTF-8 byte offset and an `Option<String>` replacement slot. Set the slot to `Some(next)` to make a formatter's change undoable. The editor consumes it and writes back `None`. Use a separate slot per view when two panes edit the same string.

For rich text, pass a `RichDocument` or a writable document field to `RichEditor::new(cx, article.body)`. Use `article.body.observed(handler)` to include changes to formatting marks. Replacing the bound document from the application starts a fresh history.

Use `.scroll_offset(viewport.offset)` to read the clamped position and request a scroll. Use `At::at_point(viewport.point, placement)` for an overlay that follows a point. Both take pairs of `f32`. Node references, focus handles and layout measurements have their own lifecycle and retain their specific types.

## Local state, shared state and changes

Pass a value to start fresh on each mount. Pass an input, model field or
writable lens to share changes in both directions. A listener can use
either form. The [runnable counter](examples/bound_counter.rs) uses the
same traits as the kit. Run it from `ui` with
`cargo run --example bound_counter` to see the observed value print `43`.

For a control with one editable value, implement `ValueView`. The trait
provides `new` and resolves the binding once per mount. Rust infers the
scope of the returned view from the `Bound` parameter.

```rust
use craft_ui::{prelude::*, rx::components::Button};

struct Counter;

impl ValueView for Counter {
    type Value = i32;

    fn render(count: Bound<i32>) -> impl IntoView {
        row()
            .child(Button::new(Text::untranslated("Add")).on_press(move |cx| cx[count] += 1))
            .child(text(move |cx| Text::data(cx[count].to_string())))
    }
}
```

Use the same constructor for all three cases inside a view.

```rust
let count = cx.input(7);
column()
    .child(Counter::new(42))
    .child(Counter::new(count))
    .child(Counter::new(42).on_change(|_cx, value| println!("{value}")))
```

For a control that stores additional fields, accept
`impl IntoBinding<'b, T>` in the constructor and store `value.into_binding()`.
Implement `Changes` by returning a mutable reference to that binding from
`value_slot`. Resolve it once in `Component::view` with
`let value = cx.place(self.value)`. Use `cx[value]` to read or write it.
The default `.with_value(source)` preserves listeners even when the source
is set last. For a custom scalar such as an application enum, pass
`Binding::own(value)` or implement `IntoBinding` on the enum. The kit
accepts plain `Option<K>`, `Vec<K>` and key sets with custom keys directly.

```rust
use craft_ui::{intl::Date, prelude::*, rx::components::DatePicker};

let open = cx.input(false);
let picker = DatePicker::new(None::<Date>)
    .open(open.observed(|_, shown| println!("Open {shown}")))
    .on_change(|_, date| println!("Selected {date:?}"));
```

A direct parent write to `cx[open]` updates the picker silently. Use
`.observed(...)` for a secondary property or to see the exact stored
type. Use `.on_change(...)` for the primary edit. Controls with multiple
storage formats implement `ReportsChanges`. For example, `NumberInput`
reports `&Option<f64>` and `ButtonGroup` reports a slice. A standalone
`Radio::bound(false)` accepts a value while `Radio::new(rule)` keeps its
existing checked rule. `Carousel` and `ColorPicker` retain their original
by-value callbacks for the index and color.

A select that closes on choice commits on release by default, keeping the
popup stable when a change moves its trigger. Use
`.select_on_press_up(false)` for an immediate mouse-down commit.

`SelectionControl` supplies common selection configuration to `Listbox`,
`GridList`, `Tree` and `Table`. Each automatically implements
`ReportsChanges` with `Picked<Key>`. A separate focus binding can move
without firing the selection listener.

```rust
fn choose<'b, C: SelectionControl<'b, Key = u32>>(control: C) -> C {
    control.selection(vec![1u32]).disallow_empty()
        .on_change(|_, keys| println!("{keys:?}"))
}
```

## Writing components without named lifetimes

For owned data, return `impl ViewBuilder` from a function or a method.
Rust infers the type of `cx` and the scope of the returned view. The
closure runs once when mounted. Later clicks update the cells read by
the text rule. This version of the counter consumes `initial` once. For
a parent that needs to read or reset the live count, use the shared
binding in the previous example.

```rust
use craft_ui::{prelude::*, rx::components::Button};

struct Counter {
    initial: u32,
}

impl Counter {
    fn render(self) -> impl ViewBuilder {
        move |cx| {
            let count = cx.input(self.initial);
            column()
                .child(Button::new(Text::untranslated("Add"))
                    .on_press(move |cx| cx[count] += 1))
                .child(text(move |cx| Text::data(cx[count].to_string())))
                .into()
        }
    }
}

fn main() {
    let mut app = Harness::component(320., 160., Counter { initial: 1 }.render());
    app.click("@Add");
    assert!(app.exists("2"));
}
```

The same result works as `.child(counter.render())`. A struct with many
reactive fields can derive `Model` and call `cx.model(self)`
inside the closure. The struct holds ordinary data. The generated field
handles stay local to the mount.

For an input the parent already owns, return `impl ScopedViewBuilder`.
Rust ties the hidden lifetime on the result to the one on the input.
The following example also works with a concrete `TextInput` return
type if the helper can construct the field immediately.

```rust
use craft_ui::{prelude::*, rx::components::TextInput};

fn address(value: Input<String>, label: Text) -> impl ScopedViewBuilder {
    move |_| TextInput::new(value).label(label).into()
}
```

The distinction matters when hiding and showing a form. State created
inside the conditional branch starts fresh on each mount. Create an
address in the checkout and pass its handle to the field if the address
must survive. Compare [the owned checkout](examples/owned_components.rs)
with [the structured checkout](examples/structured_components.rs). The
structured version additionally exposes a read-only validation handle and
a reset method to other components. Run both from `ui/` with
`cargo run --example owned_components` and
`cargo run --example structured_components`.

### Sharing a handler

In a `#[view]` function, a closure kept in a `let` can take a plain
`&mut Ui` or `&Ctx` and use the function's cells. The macro names the scope.

```rust
use craft_ui::{prelude::*, rx::components::Button};

#[view]
fn counter(cx: &mut Ui) {
    let count = cx.input(0u32);
    let add = move |cx: &mut Ui| cx[count] += 1;
    column()
        .child(Button::new(Text::untranslated("Add")).on_press(add))
        .child(Button::new(Text::untranslated("Add two")).on_press(move |cx| { add(cx); add(cx); }))
        .child(text(move |cx| Text::data(cx[count].to_string())))
}
```

The macro does this for a `let` in the function's own body, not inside a row
or a branch. Those have scopes of their own, so give them a `#[view]`
function each when they need a shared handler. It reads any bare `Ui` or
`Ctx` as Craft's: write a type of your own with that name by its path.

Write `&mut Ui<'_>` for a closure that uses no cells and is called from
several scopes. Outside `#[view]`, name the scope yourself:
`fn counter<'b>(cx: &mut Ui<'b>) -> View<'b>` and `|cx: &mut Ui<'b>|`.

### Using the page's state in a table cell

Build the column with `cell`. Its closure takes one `TableCell`, holding the
row's context, entry and state. `view` takes them apart, and Rust then loses
track of the page outliving the row, so its cells can use only the row.

```rust
Table::new(expenses).column(move |c| c.cell(Msg::Remove, move |TableCell { entry, .. }| {
    let id = *entry.key();
    Button::new(Msg::Remove).on_press(move |cx| { cx.remove(expenses, &id); }).into()
}))
```

### How scope inference works

`ScopedViewBuilder<'s>` bounds a closure from `&mut Ui<'s>` to
`View<'s>`. `ViewBuilder` requires that bound for **every** mounting
scope. The two blanket implementations give the compiler an expected
closure signature. Both use the existing function implementation of
`Component`, with its normal conversion to a view. These bounds add no
wrapper, reference count, allocation or runtime lookup of their own.

Name the scope when storing handles on a struct, when two independently
borrowed parameters could supply the result lifetime, or when a generic
API needs to express a particular scope relationship. A project that
denies `elided_lifetimes_in_paths` will also require `Input<'_, String>`
and `impl ScopedViewBuilder<'_>` in the second example. The fully owned
example works under that lint. Keep using `#[view]` for an ordinary
function taking `&mut Ui` and returning a view.

### Comparison with GPUI

The [benchmark dependency](compare-gpui/Cargo.toml) uses GPUI pre-release
0.3.12, a snapshot of Zed at `d2a4fb6`.

* [Render and RenderOnce](https://docs.rs/crate/gpui-pre/0.3.12/source/src/element.rs#164)
  require `'static` implementors. The first borrows a retained view
  mutably. The second consumes a component. Owned values can be dropped
  normally even when their types satisfy `'static`.
* [App and entity ownership](https://docs.rs/crate/gpui-pre/0.3.12/source/src/_ownership_and_data_flow.rs)
  puts retained state in the app. A strong
  [Entity](https://docs.rs/crate/gpui-pre/0.3.12/source/src/app/entity_map.rs#515)
  keeps the state alive. Reading it borrows the app. A weak handle can
  fail to upgrade after the last strong reference goes away.
* [Context](https://docs.rs/crate/gpui-pre/0.3.12/source/src/app/context.rs#20)
  carries the temporary app borrow. Its
  [listener](https://docs.rs/crate/gpui-pre/0.3.12/source/src/app/context.rs#241)
  captures a weak handle and reacquires access when the event fires.

Craft can use the same separation between owned inputs and a temporary
context while retaining its scoped reactive cells. A `ViewBuilder` is
closer to a one-shot component than a retained GPUI entity. It cannot
keep a removed row's cells alive or store them for an unrelated window.
Those restrictions remain compile-time checks. Use an explicitly scoped
state object when the parent needs a persistent API to its child's cells.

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

### Sharing behavior across controls

Import `craft_ui::prelude::*` for the traits. Use the smallest bound a
helper needs. For example, a shortcut can target any focusable control,
including a field inside a composite.

```rust
use craft_ui::{prelude::*, rx::components::{Button, TextInput}};

fn target<'b, C: Focusable<'b>>(control: C, focus: FocusHandle<'b>) -> C {
    control.focus_handle(focus).tab_stop(false)
}

fn search<'b>(cx: &mut Ui<'b>, caption: Text, name: Text) -> View<'b> {
    let focus = cx.focus_handle();
    let query = cx.input(String::new());
    column()
        .child(Button::new(caption).on_press(move |cx| {
            focus.request(cx);
        }))
        .child(target(TextInput::new(query).accessibility_label(name), focus))
        .into()
}
```

* `Accessible` provides `accessibility_label` and `accessibility_description`
  on every kit component. Pass the same localized `Text` as for a visible
  label. A named layout box becomes a group. Explicit roles and decorative
  presentation are preserved. On a dialog the metadata belongs to the
  panel each time it opens.
* `Focusable` provides `focus_handle`, `autofocus` and `tab_stop` for a
  control with a keyboard target. Autofocus is opt-in. The default keeps
  the control's own Tab behavior. Skipping Tab still allows a direct
  request. A listbox enters through its active option. Use `reveal` to
  scroll a target into view without moving focus.
* `Pressable` provides `on_press`, `on_long_press` and `long_press_duration`.
  A press observes the existing activation, so a checkbox still toggles
  once. A successful pointer hold consumes the click. The default hold
  time is 500 ms. Pass a `core::time::Duration` to change it.
* `Interactive` combines `Accessible`, `Focusable` and `Pressable`.
  `InteractiveControl` adds `Disable`, `Styled` and `IntoView`. A helper
  that observes activation can accept a custom control without requiring
  a disabled rule or style storage. A helper that styles and mounts a
  button can ask for the stronger bound.
* `Scrollable` connects `cx.scroll_handle()` to the viewport. `ScrollControl`
  provides `offset`, `max_offset`, `scroll_to`, `scroll_by`, `scroll_to_top`,
  `scroll_to_bottom`, `is_at_top` and `is_at_bottom`. Positions are
  `(x, y)` in logical pixels. Vertical shortcuts preserve the horizontal
  offset. These reads are snapshots. Keep an offset binding for reactive
  updates. A table handle targets the scrolling rows beneath the header.

Rust supplies each combined trait through a blanket implementation.
Implement only the underlying traits on your control. The same applies
to `ScrollableView`, which combines `Scrollable`, `Accessible` and
`IntoView`. This helper accepts a table, a scroll area or a raw element.

```rust
use craft_ui::prelude::*;

fn history<'b>(
    child: impl ScrollableView<'b>,
    position: ScrollHandle<'b>,
    name: Text,
) -> View<'b> {
    child.scroll_handle(position).accessibility_label(name).into_view()
}
```

Give each mounted target its own handle. Handles are copyable, support
`.within()` in a shorter child scope, and clear when the target unmounts.
A request on a detached handle returns false. The structural `rx::Show`,
`rx::Switch` and `rx::access::Access` choose content. Attach capabilities
to the control inside the branch.

For a custom control, store `Capabilities<'b>` and implement
`CapabilityTarget::capabilities_mut` to return it. This supplies
`Accessible`. Implement `Focusable` or `Pressable` to opt into their
default methods. Call `caps.apply(element)` on the existing semantic
element or `caps.apply_when(element, enabled)` to guard activation.
The element supplies its own role, focusability and disabled state.
For a separate scroll surface, implement `Scrollable::scroll_handle`
with `caps.set_scroll_handle(handle)` and pass the viewport through
`caps.viewport(viewport)` before applying the remaining options.
See `tests/capabilities.rs` for custom and built-in examples.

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
