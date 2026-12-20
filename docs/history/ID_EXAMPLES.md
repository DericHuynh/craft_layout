# Component ids in a large codebase: a mock

> **Historical.** A mock of a proposed id design (`STYLING.md` §4.9, here); it does not compile.

A mock application, **Acme Tracker**, showing how element ids would be declared, scoped,
matched and tested under the keys design (`STYLING.md` §4.9). It is shown twice: with
ids **required** on every component, and with ids **optional**. It doesn't compile;
the APIs are the proposed ones.

The codebase:

```text
acme/
  acme_ui/            shared components on top of craft_ui (its own crate)
    src/toolbar.rs
  app/
    src/main.rs       the root: pages, dialogs, the keymap
    src/ids.rs        the app's top-level id enum
    src/issues/       feature: the issue list       (mod.rs, ids.rs)
    src/detail/       feature: the issue dialog     (mod.rs, ids.rs)
    src/settings/     feature: settings             (mod.rs, ids.rs)
    src/analytics.rs  click tracking by id
  app/tests/
    issues.rs         harness tests
    e2e.rs            locale-independent automation
```

---

## Part 1: what is the same in both versions

### Each feature owns its ids

Every feature module declares one plain enum, exhaustive, because the module owns it.
Nobody outside the module invents ids for it.

```rust
// app/src/issues/ids.rs
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Issues {
    Filter,
    NewIssue,
    List,
    Row(IssueId),          // data-carrying: one id per issue, no format!
    Assignee(IssueId),
}
impl Names<kind::Id> for Issues {}

// app/src/detail/ids.rs
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Detail { Dialog, Title, Status, Comment, Save }
impl Names<kind::Id> for Detail {}

// app/src/settings/ids.rs
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Settings { Theme, Density, Notifications, SignOut }
impl Names<kind::Id> for Settings {}
```

### The root says where each feature is mounted

A feature doesn't know where it is mounted. The root wraps it in an **id scope**: every
id inside gets the scope's key as its first path segment. This is the one addition to
§4.9 that a large codebase needs: features compose without knowing each other's ids.

```rust
// app/src/ids.rs
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page { Issues, Settings }
impl Names<kind::Id> for Page {}

// app/src/main.rs
fn app<'a>(cx: Cx<'a>) -> View<'a> {
    let page = cx.signal(Page::Issues);
    h_flex()
        .child(sidebar(cx, page))
        .child(switch()
            .case(move || page.get() == Page::Issues, |cx| id_scope(Page::Issues, issues::page(cx)))
            .case(move || page.get() == Page::Settings, |cx| id_scope(Page::Settings, settings::page(cx))))
        .into_view()
}
```

The resulting paths:

```text
Page::Issues / Issues::Row(IssueId(42))
Page::Issues / Issues::Row(IssueId(42)) / Part::Trigger      ← a menu inside the row (kit part)
Page::Issues / Detail::Dialog / Part::Close                  ← the dialog's close button (kit part)
Page::Settings / Settings::Theme / Part::Item(1)             ← second radio of the theme group
```

### The shared component crate names its own parts

`acme_ui` is a library: it declares an `#[open_enum]`, because apps match on it and it
will grow. Its parts nest under whatever id the app gives the component.

```rust
// acme_ui/src/toolbar.rs
#[craft_ui::open_enum]
pub enum ToolbarPart { Overflow, OverflowMenu, Item(u16) }
impl Names<kind::Id> for ToolbarPart {}

impl<'a> IntoView<'a> for Toolbar<'a> {
    fn into_view(self) -> View<'a> {
        // A part is relative to the toolbar's own id, whatever the app called it.
        h_flex()
            .children(self.items.into_iter().enumerate().map(|(i, item)| item.part(ToolbarPart::Item(i as u16))))
            .child(Button::new_part(ToolbarPart::Overflow).icon(IconName::Ellipsis))
            .into_view()
    }
}
```

`acme_ui::ToolbarPart::Item(0)` and `craft_ui::Part::Item(0)` are different names,
because names are told apart by type, so the two libraries cannot collide.

### Delegation and analytics match on segments

One handler at the root sees every click, and matches on the path. Nothing parses
strings. Renaming `Issues::NewIssue` is a compile error here until this is updated.

```rust
// app/src/analytics.rs
pub fn track<'a>(root: Div<'a>) -> Div<'a> {
    root.on_click_within(|id: &Id| {
        let event = match (id.get::<Page>(), id.get::<Issues>(), id.get::<Detail>(), id.get::<Part>()) {
            (_, Some(Issues::NewIssue), _, _) => "issue.new",
            (_, Some(Issues::Row(_)), _, None) => "issue.open",
            (_, _, Some(Detail::Save), _) => "issue.save",
            (_, _, Some(Detail::Dialog), Some(Part::Close)) => "issue.dismiss",
            (Some(Page::Settings), _, _, _) => "settings.click",
            _ => return,
        };
        analytics::send(event);
    })
}
```

### Duplicates are caught where they happen

```text
craft_ui: duplicate id Page::Issues / Issues::Row(IssueId(42)) (2 live elements)
  first:  app/src/issues/mod.rs:88
  second: app/src/issues/mod.rs:88   (the same issue listed twice: the list's key is wrong)
```

Debug builds only; the location comes from `#[track_caller]` on `.id()`.

---

## Part 2, version A: ids required

Every component constructor takes an id.

```rust
// app/src/issues/mod.rs
pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    let query = cx.signal(String::new());
    v_flex()
        .child(
            Toolbar::new(Issues::Toolbar)                         // had to add Toolbar to the enum
                .item(Button::new(Issues::NewIssue).label("New issue").on_click(new_issue))
                .item(Button::new(Issues::Refresh).icon(IconName::Refresh))   // and Refresh
                .item(Separator::new(Issues::ToolbarSeparator))   // and a separator, which nobody targets
        )
        .child(TextInput::new(Issues::Filter, query).placeholder("Filter"))
        .child(
            v_flex().id(Issues::List).children(for_each(
                move || issues(query.get()),
                |issue| issue.id,
                |cx, issue, _| row(cx, issue),
            )),
        )
        .into_view()
}

fn row<'a>(cx: Cx<'a>, issue: &'a ReadSignal<Issue>) -> View<'a> {
    let id = issue.get().id;
    h_flex()
        .id(Issues::Row(id))
        .child(Checkbox::new(Issues::RowDone(id)).checked(move || issue.get().done))   // more ids
        .child(text(move || issue.get().title))
        .child(Avatar::new(Issues::Assignee(id)).name(move || issue.get().assignee))
        .child(Badge::new(Issues::RowPriority(id)).child(...))                         // decorative, still named
        .into_view()
}
```

What it costs in a large codebase:
- **The enums grow with every decorative element.** In this mock, `Issues` gains
  `Toolbar`, `Refresh`, `ToolbarSeparator`, `RowDone` and `RowPriority`. Across 40
  features that is hundreds of variants nobody references.
- **Placeholder ids appear.** Under deadline pressure, `Misc::Button1` and
  `Issues::Unused3` get written to satisfy the constructor. They are worse than no
  id: they look meaningful.
- **Kit-internal elements still need parts.** That's fine, since the kit's `Part`
  enum supplies them.

What it buys:
- Every element in the inspector, every analytics event and every automation step has
  a stable name.
- Nothing needs a fallback way of finding elements.

---

## Part 2, version B: ids optional

Components take an id only when something refers to it.

```rust
// app/src/issues/mod.rs
pub fn page<'a>(cx: Cx<'a>) -> View<'a> {
    let query = cx.signal(String::new());
    v_flex()
        .child(
            Toolbar::new()
                .item(Button::new().id(Issues::NewIssue).label("New issue").on_click(new_issue))  // analytics uses it
                .item(Button::new().icon(IconName::Refresh).tooltip("Refresh"))                    // named for a11y only
                .item(Separator::new())
        )
        .child(TextInput::new(query).id(Issues::Filter).placeholder("Filter"))  // e2e types into it
        .child(
            v_flex().id(Issues::List).children(for_each(
                move || issues(query.get()),
                |issue| issue.id,
                |cx, issue, _| row(cx, issue),
            )),
        )
        .into_view()
}

fn row<'a>(cx: Cx<'a>, issue: &'a ReadSignal<Issue>) -> View<'a> {
    let id = issue.get().id;
    h_flex()
        .id(Issues::Row(id))                       // delegation and scroll-to use it
        .child(Checkbox::new().checked(move || issue.get().done).accessibility_label("Done"))
        .child(text(move || issue.get().title))
        .child(Avatar::new().id(Issues::Assignee(id)).name(move || issue.get().assignee))
        .child(Badge::new().child(...))
        .into_view()
}
```

The rule a team follows:
- **Give an id when code outside the element refers to it:** delegation and analytics,
  `scroll_to`, focus targets, end-to-end automation, docs links.
- **Don't give one otherwise.** The enums then list exactly what the rest of the
  program uses; an unused variant is dead code that `rustc` warns about.

Unnamed elements still have names where they matter:
- **Accessibility.** Interactive elements must have an accessible name anyway (the
  icon-only button needs its tooltip). Tests can target them by role and name, which
  also tests accessibility:

  ```rust
  app.click(Role::Button.named(IssueMsg::Refresh));   // a typed message key, not a string
  ```

- **Devtools.** The inspector header gives every element its headless identity and a
  target a test can paste, built from the nearest named ancestor plus role and typed
  name (`STYLING.md` §4.7):

  ```text
  Page::Issues / Issues::Row(IssueId(42))
    └ checkbox AppMessage::Issues(IssueMsg::Done)  [checked: false]  name from: message
      target: within(issues(Issues::Row(IssueId(42)))).click(Role::Checkbox.named(IssueMsg::Done))
  ```

---

## Part 3: tests and automation in both versions

```rust
// app/tests/issues.rs: behavior, in English
#[test]
fn marking_an_issue_done_moves_it_to_the_end() {
    let mut app = Harness::new(1280.0, 820.0, acme::app);
    // A: by id.
    app.click(Id::from(Page::Issues).child(Issues::RowDone(IssueId(42))));
    // B: by role and typed name, within the row's id. Works in any locale.
    app.within(Id::from(Page::Issues).child(Issues::Row(IssueId(42))))
       .click(Role::Checkbox.named(IssueMsg::Done));
    assert_eq!(app.index_of(Id::from(Page::Issues).child(Issues::Row(IssueId(42)))), Some(9));
}
```

```rust
// app/tests/e2e.rs: in-process, in French
#[test]
fn create_issue_in_french() {
    let mut app = Harness::new(1280.0, 820.0, |cx| acme::app_with(cx, French));
    // Names render as "Nouveau ticket", but tests name the typed key, and the harness
    // resolves it through the active locale. Ids aren't needed just for locales.
    app.click(Role::Button.named(IssueMsg::NewIssue));
    app.type_into(Role::TextInput.named(DetailMsg::Title), "Bug");
    app.click(Id::from(Page::Issues).child(Detail::Dialog).child(Part::Ok));   // the kit's part
}
```

```rust
// acme_scripts/src/main.rs: an out-of-process typed script against the web build
use acme::messages::{AppMessage, IssueMsg};
use acme::lookups::new_issue_button;          // shared with the app's own code and tests

fn main() -> Result<(), craft_ui_script::Error> {
    let session = craft_ui_script::web("http://localhost:8765").locale(Identity).connect()?;
    let tree = session.semantics::<AppMessage>()?;   // decoded from the identity locale
    session.click(new_issue_button(&tree).expect("on the issues page"))?;
    for node in tree.walk() {
        if let Err(Untyped::Text(text)) = node.label.clone().try_into_exhaustive() {
            eprintln!("literal not localized: {text:?} at {:?}", node.id);
        }
    }
    Ok(())
}
```

With typed names, version B needs ids only where code refers to an element by
identity (analytics, scroll-to, focus targets), not to survive translation.

A team can make the paths short with a helper per feature:

```rust
// app/tests/support.rs
pub fn issues(rest: impl Names<kind::Id>) -> Id { Id::from(Page::Issues).child(rest) }
// app.click(issues(Issues::NewIssue));
```

---

## Part 4: side by side

| | A: required | B: optional |
|---|---|---|
| Ids in the `Issues` enum (this mock) | 10 | 5 |
| Every element addressable by id | Yes | No: by role and name, or by the nearest named ancestor |
| Placeholder ids (`Misc::Button1`) | Likely, under pressure | None needed |
| An unused id | Indistinguishable from a used one | `rustc` warns about the unused variant |
| Locale-independent automation | Everything | Everything: by id, or by role and typed message key |
| Tests double as accessibility checks | No | Yes, where they use role and name |
| Inspector | Every element named | Named where it matters, a structural path elsewhere |
| Kit parts (`Part::Close`, …) | Automatic | Automatic |
| Analytics and delegation | Match on ids | Match on ids (they only use named elements) |
| Migrating from today | Every `new(id)` call changes type | Every `new(id)` loses its argument, or keeps it as `.id(…)` |

**Recommendation: B.** Ids become a statement that something refers to this element.
That keeps the enums meaningful and lets `rustc` find dead ones. Role-and-name tests
cover the rest, and test accessibility at the same time.

Two things carry over from A:
- **Kit components always give their parts ids, relative to whatever id their owner
  has**, so delegation can match `Part::Close` under any dialog.
- **Scope ids are required on mounted features** (`id_scope(Page::Issues, …)`), so
  every path in the app starts somewhere meaningful.
