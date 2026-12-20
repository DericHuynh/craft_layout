# The clean API: one way to do each thing

> **Status.** Proposed 2026-12-14. The "clearly better" parts are built
> (2026-12-14), as listed below, under the names they took in the code. The
> rest (the renames, typed parts, `#[tokens]`, `Then`, the Tailwind names
> leaving the examples) is still a proposal. `tests/tour_review.rs` is the
> tour on today's API, using what is built; section 3 is the same tour on
> the full proposal.
>
> | Built | As it is in the code | Test |
> |---|---|---|
> | `.when(Condition)` on kit components | `Styled::when` takes a condition or a `bool`, for every `Styled` type | `tests/component_when.rs` |
> | Hover as a tint | `Styled::tint`; the kit's hover and pressed states become `Tint::Contrast` over an app's own background | `tests/tint.rs` |
> | `.provide` on any element | `.provide`, `.provide_rule` and `.refine` on `Element` and `View` | `tests/provide.rs` |
> | Per-instance part styles | `Select::style_part(SelectPart::.., \|look\| ..)`, options included (`SelectPart::Option`) | `tests/select_parts.rs` |
> | Rows bind model fields | `cx.cells(entry)` | `tests/bind_fields.rs` |
> | `.on_change` | `Changes::on_change` on every value control, and `TextInput::on_change`; it runs on the user's changes only | `tests/bind_fields.rs` |
> | Names that follow rules | `accessibility_label_with(rule)` on Checkbox, Switch, Radio and Select | `tests/bind_fields.rs` |
> | `cx.retain` | `Cx::retain(collection, keep)`, which returns how many went | `tests/dialog_retain_focus.rs` |
> | A dialog's outcome | `AlertDialog::on_ok` takes an `Outcome`: `()` closes, `bool` as before, `Err(why)` stays open and shows why | `tests/dialog_retain_focus.rs` |
> | `Harness::focus` | `Harness::focus(target)` | `tests/dialog_retain_focus.rs` |
> | Spacing resolved late | `.gap(axes, SpaceToken::Md)`: the refinement holds a length or a token (`Spacing`), and the element's theme resolves it | `tests/space_tokens.rs` |
>
> Spacing resolved late was measured with callgrind (`tests/perf_probe.rs`).
> Against the build before it, the standard workloads moved by less than
> 0.1%: mounting 10,000 rows −0.09%, repaint −0.01%, hover +0.06%, click
> +0.05% and Tab +0.02%. Rows whose gap is a token cost 0.33% more to mount
> than rows whose gap is a length (about 980 instructions a row). That is
> the theme tracking every token pays, as colour tokens already do. Keeping
> the token in the refinement's `gap` field means no allocation and no
> growth in `Element`. A first version kept it in the `Rare` part, which
> cost about 2,400 instructions a row. Padding, margin and radius tokens
> would follow the same pattern.

craft_ui's model stays: the scope lifetime `'b`, `cx[cell]` indexing,
messages as enums, typed names, keyed collections and the harness. The
design removes the places where there are two ways to do one thing, and
the places where the right way needs a workaround.

## 1. The rules

**1. Two contexts.** Building and handlers get `&mut Ui<'b>`, which reads,
writes and creates. Rules get `&Ctx<'b>`, which only reads, and every read is
tracked. *Built already:* `Ui` is a `repr(transparent)` wrapper that derefs
to `Ctx` (`rx/mod.rs:203`), and a rule's `&Ctx` cannot write (writing needs
`IndexMut`). Nothing changes but the docs.

**2. One kind of state handle.** `Cell`, `Derived`, `Keyed`, `Entry` and a
model's field cells are `Copy` handles branded with `'b`.
- Values are read and written with `cx[h]`.
- Collections are changed with `cx.insert(c, k, v)`, `cx.remove(c, &k)` and
  a new `cx.retain(c, |k, v| ..)`. `cx[c].retain(..)` is not possible:
  `Index` must return a reference into the store, so it can't hand back a
  proxy that records changes. Keyed writes are already tracked per key
  (`craft_planes` `insert`/`remove`, `lib.rs:3291`), so `retain` is a loop
  over them.
- Changes:
  - `cx.input` is renamed `cx.cell` (and `Input` to `Cell`), because the docs
    already call them cells.
  - `Entry` becomes `Copy` when its key is, and is indexed by value
    (`cx[task]`, not `cx[&task]`).
  - `cx.cells_of` takes an entry (`cx.cells_of(task)`), so a row gets its
    model's field cells without the collection's handle.

**3. Component properties take a value or a rule.** That covers labels,
accessible names, placeholders, `disabled` and `selected`: each takes
`impl Into<Prop<'b, T>>`, either a value or `move |cx| ..`.
- `Prop` exists (`rx/components/mod.rs:27`); today only some builders take
  it, and others add a second method (`label_with`).
- **Style properties take values, not rules.** A value can be a token
  (rule 6), which follows its provider without a rule. Anything else that
  follows cells uses `.when(rule(..), ..)`, or `.style(move |cx| ..)` (the
  current `style_with`).
- Giving every one of the roughly 2,000 style methods a rule parameter would
  turn each `Op` into a closure, for a case that tokens and conditions
  already cover.

**4. Styling has three pieces.**
- **`Style`** is a plain bag of properties. Today it's called
  `StyleRefinement`; the computed style that `Harness::computed_style`
  returns becomes `Computed`.
- **`.when(condition, |s| ..)`** adds a conditional layer.
  - The condition is a `State`, a group or peer state, a preference, a
    container query, a `bool`, or `rule(|cx| ..)`.
  - Conditions don't nest: combine them with `&`, `|` and `!`.
  - This is `Element::when` today (`rx/element.rs:567`). Every kit component
    gets it too; today they only have the `bool` form, through
    `FluentBuilder`.
- **Resolution** applies base layers first and then state layers, each in
  the order kit, recipe, instance. The kit's hover and pressed states use
  `.tint(color, amount)`, a translucent layer painted over the background,
  instead of replacing `bg`.
  - Today the kit's hover sets a fixed `bg` worked out from the variant
    (`looks.rs:58`), so an app colour is lost on hover.

**5. Parts are types, and are both styled and found by them.**
- Each component's parts become marker types in its module: `select::Trigger`,
  `select::Chevron`, `select::Option`. They replace both the `*Part` enums in
  `looks` and the matching `name::Part` values (`Part::Trigger`).
- The part you style is the part a test finds:
  `Id::new(Ids::Order).child(select::Trigger)`.
- `.part(P, |l| ..)` styles one instance.
- `.recipe(P, |o, l| ..)` styles every instance below. Its closure gets the
  component's options too (variant, size), as `Recipe::look` does today, so
  "primary buttons are pills" stays one line.
- The kit is the outermost recipe.
- **`Look` is a `Style` plus its `.when` layers.** This replaces the fixed
  `hover`/`active`/`focus`/`selected`/`disabled` fields in `recipe.rs`.
- **States stay one `State` enum.** They are the accessibility states, so
  `Role::Option.named(..)` queries and styles use one vocabulary.
  - Making each state a type checked per part would double the generics in
    every look.
  - Instead, a state that a part never enters is reported as a warning in
    debug builds (`debug::take_warnings`).
- The select's options use the list's look directly (`kit::<List>`,
  `forms.rs:585`). Moving them onto the recipe path makes them styleable.

**6. One environment mechanism.**
- `.provide(value)` or `.provide(move |cx| value)` works on any element or
  view, and `cx.env::<T>()` reads the value.
- An environment value is its own key: any `T: Clone + Default + 'static`.
  The `EnvKey` trait goes.
- The theme, messages, locale, looks and keymap are environment values.
- `.provide` pushes the value when the element mounts and pops it after its
  children have mounted: the same mount-time stack that `VIEW_STYLE` uses
  (`Work::RestoreStyle`, `rx/mount.rs`).
- **Tokens are environment values whose fields style properties take
  directly.** `#[tokens] struct Brand { accent: Color }` gives handles
  `Brand::ACCENT`. `.bg(Brand::ACCENT)` stores the handle, and style
  resolution looks it up in the element's environment, as `ColorToken`
  already is (`BaseColor::Token`).
  - Today lengths are resolved when built (`theme::space` reads the theme
    and returns pixels, `theme/scale.rs:203`). `Op::Padding`, `Op::Gap` and
    the other spacing ops will store a length *or* a token.
  - Each element's environment lookup is new work at resolution time, so it
    is measured (section 5).
- What goes: `env::provide`, `provide_rule`, `refine`, `refine_from`, `get`
  and `set`, `keymap::bind`, and the eager `colors()`, `theme::space()` and
  `radius()` reads.

**7. Units are types.**
- Pixel values: `px(12.0)` (`Px`, which exists). Angles: `Deg`. Durations:
  `Ms`. Scale steps: tokens.
- Ratios stay plain `f32`: opacity, grow weight, tint amount.
- Something a component needs is a positional argument, so an icon-only
  button can't be built without a name: `Button::icon(icon, name)` (today
  `Button::icon_only`).

**8. Names come from attributes.**
- `#[messages]` exists.
- `#[name(Id)]` exists (also `Group`, `Peer`, `State`, `Pref`, `Container`,
  `Area`, `Action`; `lib.rs:69`). The tours wrote the derives and impls by
  hand and shouldn't have.
- One new attribute, `#[tokens]`.
- Events stay a one-line trait impl (`impl Event for Finished {}`, `BUBBLES`
  defaulting to `false`).
- Environment values need only `Default`.

## 2. Where this differs from the clean-slate proposal

| Proposal | Here | Why |
|---|---|---|
| `cx[tasks].retain(..)` through a change-recording proxy | `cx.retain(tasks, ..)` | `Index` can't return a proxy; per-key tracking already exists. |
| Every property, styles included, takes a value or a rule | Component properties do; style properties take values and tokens | Tokens cover theming and providers without a closure per `Op`. |
| States typed per part (`item::Selected`) | One `State` enum, with a debug warning | It's the accessibility vocabulary; per-part types double the generics in every look. |
| `.recipe(P, \|l\| ..)` | `.recipe(P, \|options, l\| ..)` | Variants (primary, ghost) need the options. |
| Seven attribute macros | `#[messages]` and `#[name(..)]` (existing), plus `#[tokens]` | Events and environment values need no macro. |
| `#[env(default = ..)] struct Spacing(Length)` read in a rule | `#[tokens] struct Density { row_gap: Px }`, used as `.gap(Density::ROW_GAP)` | A token follows its provider without a rule in the style. |
| `.on_action(..)`, `.on_event(..)` | `.on(Cmd::X, ..)`, `.on(listen::<E>(), ..)` (existing) | One `.on` already covers every event kind. |
| `cx.query(tasks).filter(..).sort_by(cmp)` | `cx.filter(src, ..)`, `cx.sort_by(src, key)` (existing) | A key lets an insert cost `log n` (stored keys, `sort_by.rs`); a comparator that reads a cell re-sorts everything. |
| `show_if`, `when_some`, `for_each(.., \|cx, item\|)` with `impl IntoView` | `show` (one, typed by `Branch`), `for_each(src).row(\|Each { .. }\|)`, rows return `View` | A row closure is higher-ranked over its scope's lifetime (`for<'c>`), and Rust can't infer `impl IntoView<'c>` there, so rows keep `.into()`. |
| `Close::Yes` from `on_confirm` | `on_confirm` returns `()` to close, or `Err(message)` to stay open and show the message | A refusal usually says why. |
| Spacing constants `S0_5`..`S96` | The existing semantic scale `Space::XS`..`XXL`, as tokens | Themeable without editing calls; no `_5` names (section 4). |
| `.px(S3)` | `.padding_x(Space::MD)` | `.px(px(12.0))` would use "px" for two things on one line. |
| `focus starts at the root` | Unchanged: with nothing focused, the root's bindings and the window keymap apply | A binding on a board's subtree is ambiguous with no focus, because both boards bind F6. |

Kept from the proposal as written: two contexts; `Cell`; tokens as
structs; parts as types; `.part` and `.recipe` with one closure shape;
`.provide` on any element; `.name(..)` taking a rule; `.on_change`;
`.each_row`; `tint`; `Deg` and `Ms`; `Button::icon(icon, name)`; required
choices decided by the cell type.

## 3. The tour

```rust
//! craft_ui: the task tour, written against the clean API.

use craft_ui::prelude::*;
use craft_ui::kit::{AlertDialog, Button, Checkbox, IconName, Select, TextInput};
use craft_ui::kit::select;

// --- Words -------------------------------------------------------------------------

#[messages]
pub enum Msg {
    #[text("Tasks")] Title,
    #[text("New task")] NewTask,
    #[text("Add")] Add,
    #[text("Open only")] OpenOnly,
    #[text("Compact")] Compact,
    #[text("{0} open")] Open(usize),
    #[text("Nothing to do")] Empty,
    #[text("Clear done")] ClearDone,
    #[text("Remove finished tasks?")] Confirm,
    #[text("Remove")] Remove,
    #[text("Mark “{title}” done")] MarkDone { title: String },
    #[text("More for “{title}”")] More { title: String },
    #[text("Finished “{title}”")] Finished { title: String },
    #[text("By rank")] ByRank,
    #[text("By title")] ByTitle,
    #[text("Loaded {0} suggestions")] Loaded(usize),
}

translations! { pub German for Msg as "de" {
    Msg::Title => "Aufgaben",
    Msg::NewTask => "Neue Aufgabe",
    Msg::Add => "Hinzufügen",
    Msg::OpenOnly => "Nur offene",
    Msg::Compact => "Kompakt",
    Msg::Open(n) => "{n} offen",
    Msg::Empty => "Nichts zu tun",
    Msg::ClearDone => "Erledigte entfernen",
    Msg::Confirm => "Erledigte Aufgaben entfernen?",
    Msg::Remove => "Entfernen",
    Msg::MarkDone { title: t } => "„{t}“ als erledigt markieren",
    Msg::More { title: t } => "Mehr zu „{t}“",
    Msg::Finished { title: t } => "„{t}“ erledigt",
    Msg::ByRank => "Nach Rang",
    Msg::ByTitle => "Nach Titel",
    Msg::Loaded(n) => plural!(n, one: "{n} Vorschlag geladen", other: "{n} Vorschläge geladen"),
}}

// --- Names ---------------------------------------------------------------------------

#[name(Id)]     enum Ids { Draft, Add, OpenOnly, Order, Count, Last, Clear, Suggestions, Compact,
                           Task(u32), Check(u32), More(u32), Title(u32) }
#[name(Id)]     enum Board { Mine, Team }
#[name(Group)]  enum Card { Row }
#[name(Action)] enum Cmd { ToggleOpenOnly }

#[derive(Clone)]
struct Finished(String);
impl Event for Finished { const BUBBLES: bool = true; }

// --- Tokens: environment values whose fields style properties take ------------------

/// The room between a row's parts. `.gap(Density::ROW_GAP)` resolves
/// against the nearest provider, so rows follow a provider that changes.
#[tokens]
#[derive(Clone)]
pub struct Density { pub row_gap: Px }
impl Default for Density { fn default() -> Self { Density { row_gap: px(8.0) } } }

/// App colours. The kit's own tokens are the same kind of struct
/// (`Colors`, `Radii`, `Space`, `TypeScale`).
#[tokens]
#[derive(Clone, Default)]
pub struct Brand { pub accent: Color, pub accent_soft: Color }

// --- State ---------------------------------------------------------------------------

/// `Model`: a row gets one cell per field (`cx.cells_of(task)`).
#[derive(Clone, PartialEq, Debug, Model)]
struct Task { title: String, rank: i32, done: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Order { Rank, Title }

/// What the list sorts by. A key, not a comparator: a new task is placed in
/// `log n`, and changing `order` re-sorts once.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SortKey { Rank(i32), Title(String) }

// --- Components ----------------------------------------------------------------------

pub fn tasks<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let tasks = cx.keyed::<u32, Task>();
    for (id, title) in [(1, "Write the spec"), (2, "Review the API"), (3, "Ship it")] {
        cx.insert(tasks, id, Task { title: title.into(), rank: id as i32 * 10, done: false });
    }
    let draft       = cx.cell(String::new());
    let next        = cx.cell(4u32);
    let open_only   = cx.cell(false);
    let order       = cx.cell(Order::Rank);          // a `Cell<T>`: a choice is required
    let confirm     = cx.cell(false);
    let last        = cx.cell(None::<String>);
    let suggestions = cx.cell(None::<usize>);

    let shown = cx.filter(tasks, move |cx, t| !cx[open_only] || !t.done);
    let shown = cx.sort_by(shown, move |cx, t| match cx[order] {
        Order::Rank  => SortKey::Rank(t.rank),
        Order::Title => SortKey::Title(t.title.clone()),
    });
    let open = cx.filter(tasks, |_, t| !t.done);
    let open = cx.count(open);

    // Owned by this scope: cancelled if it unmounts; `done` runs back in it.
    cx.task(async { ["Plan the week", "Water the plants"].len() },
            move |cx, n| cx[suggestions] = Some(n));

    column()
        .padding(Space::LG).gap(Space::MD).w(px(460.0))
        .radius(Radii::XL).border(px(1.0)).border_color(Colors::BORDER).bg(Colors::BACKGROUND)
        // A binding on this subtree, not the window's keymap.
        .shortcut(shortcut!("f6"), Cmd::ToggleOpenOnly)
        .on(Cmd::ToggleOpenOnly, move |cx, _| cx[open_only] = !cx[open_only])
        .on(listen::<Finished>(), move |cx, e| cx[last] = Some(e.0.clone()))
        .child(header(order, open))
        .child(add_row(tasks, draft, next))
        .child(Checkbox::new(open_only).label(Msg::OpenOnly).id(Ids::OpenOnly))
        .child(show(move |cx| cx[last].clone()).then(|Then { item: title, .. }| {
            text(move |cx| Msg::Finished { title: cx[title].clone() })
                .id(Ids::Last).text_size(TypeScale::SM).into()
        }))
        .child(show(move |cx| cx[suggestions]).then(|Then { item: n, .. }| {
            text(move |cx| Msg::Loaded(cx[n])).id(Ids::Suggestions).text_size(TypeScale::XS).into()
        }))
        // A region is not `Styled`: a style for every row says so.
        .child(for_each(shown)
            .each_row(|s| s.radius(Radii::MD))
            .row(|Each { cx, item: task, .. }| task_row(cx, task)))
        .child(show(move |cx| cx[open] == 0).then(|_| {
            label(Msg::Empty).text_color(Colors::MUTED_FOREGROUND).into()
        }))
        .child(Button::new(Msg::ClearDone).ghost().id(Ids::Clear)
            .on_click(move |cx| cx[confirm] = true))
        .child(AlertDialog::new(confirm).title(Msg::Confirm).confirm(Msg::Remove).danger()
            // `()` closes; `Err(message)` stays open and shows why.
            .on_confirm(move |cx| cx.retain(tasks, |_, t| !t.done)))
        .into()
}

fn header<'b>(order: Cell<'b, Order>, open: Derived<'b, usize>) -> Element<'b> {
    row().align_items(Align::Center).gap(Space::MD)
        .child(label(Msg::Title).text_size(TypeScale::LG).font_weight(FontWeight::SEMIBOLD))
        .child(text(move |cx| Msg::Open(cx[open]))
            .id(Ids::Count).text_size(TypeScale::SM).text_color(Colors::MUTED_FOREGROUND))
        .child(div().grow(1.0))
        .child(Select::new(order)
            .options([Order::Rank, Order::Title], |o| match o {
                Order::Rank  => Msg::ByRank,
                Order::Title => Msg::ByTitle,
            })
            .id(Ids::Order).w(px(140.0))
            // This instance's parts; the same types name them in tests.
            .part(select::Chevron, |l| l.when(State::Open, |s| s.rotate(Deg(180.0))))
            .part(select::Option, |l| l
                .when(State::Selected, |s| s.font_weight(FontWeight::SEMIBOLD).text_color(Brand::ACCENT))
                .when(State::Focus,    |s| s.tint(Brand::ACCENT_SOFT, 1.0))))
}

fn add_row<'b>(tasks: Keyed<'b, u32, Task>, draft: Cell<'b, String>, next: Cell<'b, u32>) -> Element<'b> {
    row().gap(Space::SM)
        .child(TextInput::new(draft).placeholder(Msg::NewTask).id(Ids::Draft).grow(1.0))
        .child(Button::new(Msg::Add).primary().id(Ids::Add)
            .disabled(move |cx| cx[draft].trim().is_empty())
            .on_click(move |cx| {
                let id = cx[next];
                cx[next] += 1;
                let title = core::mem::take(&mut cx[draft]);
                cx.insert(tasks, id, Task { title, rank: id as i32 * 10, done: false });
            }))
}

fn task_row<'c>(cx: &mut Ui<'c>, task: Entry<'c, u32, Task>) -> View<'c> {
    let id = task.key();
    let t = cx.cells_of(task);                            // t.title, t.rank, t.done: cells
    let active = State::group(Card::Row, State::Hover) | State::group(Card::Row, State::FocusWithin);

    row().id(Ids::Task(id)).group(Card::Row).align_items(Align::Center)
        .padding_x(Space::MD).padding_y(Space::SM)
        .gap(Density::ROW_GAP)                             // a token: follows its provider
        .when(State::Hover, |s| s.tint(Colors::FOREGROUND, 0.06))
        .when(rule(move |cx| cx[t.done]), |s| s.opacity(0.6))
        .child(Checkbox::new(t.done)                       // the field itself: no getter/setter pair
            .name(move |cx| Msg::MarkDone { title: cx[t.title].clone() })   // follows renames
            .id(Ids::Check(id))
            .on_change(move |cx, &done| if done { cx.emit(Finished(cx[t.title].clone())) }))
        .child(text(move |cx| Text::data(cx[t.title].clone())).id(Ids::Title(id)).grow(1.0))
        .child(Button::icon(IconName::EllipsisVertical, move |cx| Msg::More { title: cx[t.title].clone() })
            .ghost().compact().id(Ids::More(id))
            .opacity(0.0).when(active, |s| s.opacity(1.0)))    // `.when(Condition)` on a component
        .into()
}

/// Two boards under their own id scopes. The team board's rows follow a
/// switch, and its select triggers are taller.
fn app<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let compact = cx.cell(false);
    column().gap(Space::LG)
        .provide(Brand { accent: rgb(0x2563eb), accent_soft: rgb(0xdbeafe) })
        .child(Checkbox::new(compact).label(Msg::Compact).id(Ids::Compact))
        .child(id_scope(Board::Mine, view(tasks)))
        .child(id_scope(Board::Team, view(tasks))
            .provide(move |cx| Density { row_gap: if cx[compact] { px(2.0) } else { px(12.0) } })
            .recipe(select::Trigger, |_, l| l.h(px(44.0))))
        .into()
}

// --- Tests ---------------------------------------------------------------------------

fn mine(id: impl Names<kind::Id>) -> Id { Id::new(Board::Mine).child(id) }
fn team(id: impl Names<kind::Id>) -> Id { Id::new(Board::Team).child(id) }

#[test]
fn a_subtree_shortcut_runs_while_focus_is_inside() {
    let mut app = Harness::rx(700.0, 900.0, app);
    app.focus(mine(Ids::Check(1)));
    app.press(Key::F(6));
    assert!(!app.exists(mine(Ids::Task(1))));
    assert!(app.exists(team(Ids::Task(1))), "the other board has its own state");
}

#[test]
fn the_row_menu_shows_on_focus_as_well_as_hover() {
    let mut app = Harness::rx(700.0, 900.0, app);
    let opacity = |app: &Harness| app.computed_style(mine(Ids::More(1))).opacity;
    assert_eq!(opacity(&app), 0.0);
    app.focus(mine(Ids::Check(1)));                       // no pointer involved
    assert_eq!(opacity(&app), 1.0);
    app.focus(Ids::Compact);
    assert_eq!(opacity(&app), 0.0);
}

#[test]
fn hover_tints_the_apps_own_colour() {
    let mut app = Harness::rx(400.0, 200.0, |_| Button::new(Msg::Add).id(Ids::Add).bg(rgb(0x2563eb)).into());
    app.hover(Ids::Add);
    let s = app.computed_style(Ids::Add);
    assert_eq!(s.bg, rgb(0x2563eb).into(), "the app's colour stays");
    assert!(s.tint.is_some(), "the kit's hover is a layer over it");
}

#[test]
fn parts_are_styled_per_instance_and_per_subtree() {
    let mut app = Harness::rx(700.0, 900.0, app);
    assert_eq!(app.bounds(team(Ids::Order).child(select::Trigger)).height, 44.0);
    assert_ne!(app.bounds(mine(Ids::Order).child(select::Trigger)).height, 44.0);
    app.click(team(Ids::Order));
    let rank = app.within(team(Ids::Order)).find(Role::Option.named(Msg::ByRank));
    assert_eq!(app.computed_style(rank).font_weight, FontWeight::SEMIBOLD);
}

#[test]
fn rows_follow_a_provider_that_changes() {
    let mut app = Harness::rx(700.0, 900.0, app);
    let gap = |app: &Harness| app.bounds(team(Ids::Title(1))).x - app.bounds(team(Ids::Check(1))).right();
    assert_eq!(gap(&app), 12.0);
    app.click(Ids::Compact);
    assert_eq!(gap(&app), 2.0, "existing rows took the new value");
}

#[test]
fn the_dialog_removes_finished_tasks() {
    let mut app = Harness::rx(700.0, 900.0, app);
    app.click(mine(Ids::Check(2)));
    app.click(mine(Ids::Clear));
    app.click(Role::Button.named(Msg::Remove));
    assert!(!app.exists(mine(Ids::Task(2))));
    assert!(app.exists(team(Ids::Task(2))));
}

#[test]
fn shows_in_german() {
    let app = Harness::rx(700.0, 900.0, |cx| app(cx).provide(German));
    assert_eq!(app.text(mine(Ids::Count)), "3 offen");
    assert!(app.untranslated_texts().is_empty());
}
```

## 4. Spacing: tokens, not a fixed scale

The clean-slate draft used Tailwind's numeric steps as constants (`S3` = 12px).
Those can't be themed, which breaks rule 6. craft_ui already has a semantic
scale, `SpaceToken { Xs, Sm, Md, Lg, Xl, Xxl }` (4, 8, 12, 16, 24 and 32px
by default), which a theme can change (`Theme::with_space`,
`theme/scale.rs`). What it lacks is late resolution: `theme::space(token)`
returns pixels when called. So:

- `Space` becomes a `#[tokens]` struct with one field per step. `Space::MD`
  is a handle, resolved against the element's environment like a colour.
- `.provide(Space::COMPACT)` on a subtree tightens everything inside it,
  existing rows included, without rebuilding them.
- A fixed length is `px(..)`. The Tailwind names (`p_4`, `gap_3`) stay behind
  the opt-in `tailwind` feature, which exists for the kit's own looks, and
  leave the examples and docs.
- **Pixels, not rem.** craft_ui has no text-size setting for a rem to follow.
  If one is added, it scales the `Space` and `TypeScale` tokens, and calls
  don't change.
- **No half-step names.** The semantic scale has no 0.5 or 1.5 steps. A design
  that needs one adds a field to its own tokens struct.
- Tests that measure a gap measure it under the default tokens, which the
  harness mounts with unless told otherwise.

## 5. What it costs

- **Lengths resolved late.**
  - `Op::Padding`, `Op::Gap`, `Op::Margin` and the radius ops hold a length or
    a token, instead of an `f32`.
  - Resolution does one environment lookup for each token it meets.
  - Measure on `wasm-bench` and the mount-all benchmark before and after. The
    change lands only if those don't regress.
- **One more macro.** `#[tokens]` generates the struct's handles and its
  lookup. `#[name]` is reused for every kind of name; events and environment
  values need none.
- **Rows still say `.into()`.** It is a limit of Rust's closure inference
  over higher-ranked lifetimes, not a choice here.
- **Typed parts.** Each `*Part` enum in `looks` becomes a module of unit
  types, and `Recipe` and `Look` gain a part parameter. Reusable state styles
  are written as `fn interactive<P: Part>(l: Look<P>) -> Look<P>`; plain
  `Style` bags stay untyped.
- **Migration.** About 100 test files, the gallery and the examples move:
  `input` → `cell`, `env::*` → `.provide`, `style_with` → tokens or
  `.style`, and `*Part` enums → part types. Each step below is a mechanical
  rewrite plus the new API, and lands with green suites.

## 6. Order of work

Each step lands on its own: suites green (normal, check, audit, no_std),
gallery rebuilt and published.

1. **Names and handles.**
   - Write `#[name(..)]` everywhere the derives and impls are written by hand.
   - Rename `input`/`Input` to `cell`/`Cell`.
   - Make `Entry` `Copy` when its key is, and index it by value.
   - `cx.cells_of(entry)`; `cx.retain`.
2. **`.when` on every component.** Conditions ride on `Inner::Styled` to the
   component's root (the `styled_tops` path), like the style from V2.
3. **Props.**
   - Builders take `impl Into<Prop>`: `.name`, `.label`, `.placeholder`,
     `.disabled`, `.selected`.
   - `label_with` and `accessibility_label` go.
   - Controls get `.on_change`.
   - `Binding::Split` goes once rows bind model cells.
4. **`.provide` and `cx.env`.** Mount-time push and pop; `EnvKey` and the
   `env::*` functions go; the keymap becomes an environment value.
5. **Tokens.**
   - `#[tokens]`.
   - `BaseColor::Token` generalised to any tokens struct.
   - Length ops hold tokens.
   - `Colors` (from `ThemeColors`), `Space`, `Radii` and `TypeScale` replace
     `ColorToken`, `SpaceToken`, `RadiusToken` and `TextToken`.
   - The eager readers go.
6. **Looks.**
   - `Look` becomes a style plus `.when` layers.
   - `tint`, and the kit's hover and pressed states use it.
   - Part types replace the `*Part` enums and `name::Part`.
   - `.part` and `.recipe`.
   - The select's options move onto the recipe path.
   - The warning for states a part never enters.
7. **Regions.**
   - `Row` becomes `Then` (it clashed with `row()`).
   - `EntryRow` folds into `Each`.
   - `for_each` and `for_each_in` become one `for_each` over any source.
   - `.each_row`; regions stop being `Styled`.
8. **Style names and units.**
   - All-sides methods are the short ones: `padding`, `padding_x`,
     `padding_y`, `padding_at(Sides, ..)`, and the same for `border`,
     `margin` and `radius`.
   - `Deg` and `Ms`.
   - The examples leave the Tailwind names.
9. **Dialogs and the harness.**
   - `on_confirm` closes on `()` and stays open on `Err(message)`.
   - `Harness::focus(target)` and `Within::find(query)`.
   - The tour above becomes `tests/tour_clean.rs`, and `tour.rs` and
     `tour_review.rs` go.
