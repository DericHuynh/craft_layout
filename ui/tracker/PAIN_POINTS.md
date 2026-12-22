# Pain points: building a multi-screen app on craft_ui

Found by writing `tracker` the way an app developer would, using the public
API only. The app is about 1,000 lines:

- seven screens: dashboard, issue list, issue detail, kanban board, projects,
  settings, and an issue window;
- a sidebar, a top bar, keyboard shortcuts, two dialogs, toasts, and async
  loading with retry;
- 240 seeded issues;
- eleven flow tests in `tests/flows.rs`;
- a desktop entry point in `examples/desktop.rs`.

Severity levels:

- **bug**: wrong behaviour.
- **major**: a workaround that spreads through the app, or a correct-looking
  pattern that quietly does the wrong thing.
- **minor**: friction, such as a lookup, a newtype or a longer line.

Each entry lists where it happened, what the code had to be instead, and a
suggested fix.

## Status (2026-12-02)

Every bug and every major item below is fixed. The tracker no longer has any
of the workarounds described here. Regression tests are in
`ui/tests/tracker_findings.rs`, and the tracker's own twelve flows are in
`tracker/tests/flows.rs`.

| Item | Fix |
|---|---|
| B1 | The default primary modifier follows the target OS: Command on macOS (and on the web, until the host says otherwise with `platform::set_primary_is_command`), Control elsewhere. New public API: `platform::primary_is_command()`, `Modifiers::primary()` and `Harness::press_shortcut(shortcut)`. |
| B2 | A growing item stretches across its parent's other axis like any other item (`style::stretch_in_fitted_parent`). |
| B3 | A badge's count is fit-content and doesn't wrap, so "99+" grows the badge into a pill. |
| M1 | `switch(..).content_case(..)` cases get `&mut Sub<'c, 'b>`, as `show` does, so a page can use the app's state. |
| M2 | `switch(..).content_match(select, content)` handles a case with a parameter (`Route::Issue(id)`). The page gets the parameter and is rebuilt when it changes. |
| M3 | Inputs (`TextInput`, `Select`, `Switch`, `Checkbox`, `Slider`, `RadioGroup`, `TabBar`, `Accordion`, `Pagination`, `ButtonGroup`) bind to any place, including a collection's entry. `lens(place, get, get_mut)` makes a place of a field (`lens(entry, \|i\| &i.title, \|i\| &mut i.title)`). `Select::controlled` and `Switch::controlled` handle conversions and settings. `rx::dark(cx)` and `theme::set_dark` make the theme bindable. |
| M4 | The pick closures of `cx.filter`, `cx.sort_by` and `cx.select` receive `cx`, so a selection follows a search box, filters and a sort choice. It stays per-key incremental for edits that keep an entry's place. |
| M5 | `rx::Shared<K, V>`, app-level collections. `cx.shared(&store)` returns a window's live `Keyed` view of the store, so `each_of`, selections and entry writes work across windows with per-key updates. |
| Minor 1 | `Keyed`, `Lens`, `Place`, `PlaceMut` and `lens` are re-exported from `craft_ui::rx`. |

| Minor 2 | `cx.first(selection, n)` keeps the first `n` entries of a selection. The dashboard's "recently updated" list is `cx.first(cx.sort_by(..), 8)`. |
| Minor 3 | `Select::labeled(value, \|cx, item\| name)`, `controlled_labeled` and `.label_with(..)` name items without `Display` and without a newtype. The tracker's `Assignee` and `ProjectOption` are gone. |
| Minor 4 | `Progress::fraction(..)` takes 0 to 1; `Progress::new` is documented as 0 to 100. |
| Minor 5 | `Theme::with_accent(&self, ..)` borrows, so `set_theme(theme().with_accent(c))` compiles. |
| Minor 6 | `ColorToken::Card`, `CardForeground`, `Destructive` and `DestructiveForeground` alias the kit's own tokens. |
| Minor 7 | `components::TagVariant` names a tag's variant type. |
| Minor 8 | `Resource::loaded(cx)` gives the value once loaded (with a `Result`, `Some(Err(..))` is the failed state), and `loading(cx)` says whether a fetch is in flight. |
| Engine divergence | Was: in a fit-content parent, a stretched child with an explicit minimum contributed its minimum alone. Now its content counts, its minimum is a floor, and it still takes the parent's size (`style::stretch_in_fitted_parent`). This also fixed a `Kbd` chip clipped to 20px (its frozen value was the bug). |

Performance, measured with callgrind:

| action | before | after | change |
|---|---|---|---|
| open the issue list | 213M instructions | 196M | −8% |
| open the board | 232M | 230M | |
| move one card | 58M | 58M | |

What the fixes were:
- The row region is linear per row; it used to be cubic in the rows.
- A text element is shaped once, with its own style.
- A token-styled element skips its redundant first style run.

The remaining cost is spread over per-element setup (reactive rules, layout parameters), layout (about 43M) and paint (about 37M) for roughly 1,700 elements. A card move is dominated by re-laying out and repainting the cards that shift. Making a shift cost no repaint belongs to the compositor work (`COMPOSITOR.md`). These remain open.

## Bugs

### B1. Primary-key shortcuts never fire on Linux or Windows
**Where:** `lib.rs` `bind_keys`, `tests/flows.rs`.

`Shortcut::primary(Key::Char('n'))`, Ctrl+N, does nothing on Linux.
`Platform::primary_is_command()` defaults to `true` on every OS, and neither
the desktop runner nor the web host overrides it. So "primary" means Command
everywhere, and only Cmd+N fires.

**Effect:** every `mod-` shortcut is dead on Linux and Windows desktops.

**Related, minor:**
- `platform::platform()` is private, so a test can't ask which modifier is
  primary.
- `Modifiers` has no `primary()`.
- `Harness` can't press a `Shortcut`. `tests/flows.rs` hard-codes Command
  to match the bug.

**Fix:**
- Default to `cfg!(target_os = "macos")`, and have the web host report the
  browser's OS.
- Add `Modifiers::primary()` and `Harness::press_shortcut(Shortcut)`.

### B2. `.item(column, |it| it.flex_1())` cuts the column to one line
**Where:** `projects.rs`, each project row: a key, a name above a
description, and a count.

The flexible column is laid out one line tall, and its second line spills
over the row's border. A minimal case, a row holding a two-line column:

| the column as | row height | column height |
|---|---|---|
| `.child(col)` | 74 | 40 |
| `.item(col, \|it\| it.flex_1())` | 54 | 20 |

**Likely cause:** `flex_1` (`flex: 1 1 0%`) is stored in the child's own
style, and its zero basis is applied along the child's own main axis
(vertical, for a column) instead of the parent row's.

**Effect:** any growing multi-line block beside fixed content is cut off.
That covers list rows, cards and toolbars.

**Fix:** in the layout engine, read item properties against the parent's
axis.

### B3. A badge clips its count
**Where:** `ui.rs` sidebar.

`Badge::new().count(..)` with 192 open issues renders "99+" (correct, the
default `max` is 99) inside a fixed circle that shows only "9". The circle
should grow into a pill for longer text.

## Major

### M1. A routing `switch` can't capture app state
**Where:** `screens/mod.rs`.

The natural router is

```rust
switch(move |cx| Screen::of(cx[store.route]))
    .content_case(Screen::Issues, move |cx| issues::screen(cx, store))
```

It fails to compile ("`'b` must outlive `'static`").

**Why:** `content_case` takes `for<'c> Fn(&mut Ui<'c>) -> View<'c>`, which
loses the bound that the app (`'b`) outlives the screen. That's the same
rustc limitation `Row` and `show` already work around by handing out
`&mut Sub<'c, 'b>`.

**Workaround:** six `show(..)` calls, one per screen.

**Fix:** have `content_case` and `content_or_default` take
`Fn(&mut Sub<'c, 'b>) -> View<'c>`, as `show` does.

### M2. A screen with a parameter keeps showing its first value
**Where:** `screens/mod.rs`, the issue detail screen.

With `show(on(Screen::Issue), ..)`, the screen reads `Route::Issue(id)` once,
when it's built. Going from issue #4 to a new issue #241 (creating one while
#4 is open) left the top bar saying "Issue #241" over #4's title and fields.
`when(..)` has the same problem: it keeps its branch while the value
changes. The working pattern is `keyed(route → Some((id, id)), ..)`, which
rebuilds the screen per id.

Nothing pointed to it. The wrong version compiles, passes the simple tests,
and fails only on a direct move between two parameter values.

**Fix:** a router whose cases take their parameter and rebuild when it
changes, for example
`.content_case_with(|r| match r { Issue(id) => Some(id) }, |cx, id| ..)`.
At minimum, document that `when` keeps its branch.

### M3. Inputs bind only to plain cells, not to records or app settings
**Where:**
- `detail.rs`: title, status, priority and assignee.
- `settings.rs`: dark mode and compact rows.

`TextInput::new`, `Select::new` and `Switch::new` take a `Write` handle. An
issue lives in a collection, and `Entry` is a `PlaceMut`, not a `Write`, so
none of them can edit `cx[entry].status` directly. The theme and the
preferences aren't cells at all.

**Workaround:** each edited field gets a shadow cell and an effect that
writes it back:
- `detail.rs`: three effects and four cells;
- `settings.rs`: two effects, with the switch initialised from `theme().dark`.

Two-way sync like this goes stale if the record changes elsewhere.

**Fix:**
- Accept `PlaceMut` in the inputs, plus a field projection of an entry (the
  engine has `Field` for cells).
- Or give every input a `controlled(get, set)` constructor, as `Checkbox`
  already has.
- Expose the theme's dark flag and the preferences as places.

### M4. A selection can't depend on UI state
**Where:** `issues.rs`.

`cx.filter` and `cx.select` take `Fn(&V) -> ..` with no `cx`. A list
filtered by a search box, a status select or a sort choice therefore can't
be a `Selection`. It falls back to a `derive` of ids plus
`each(.., |id| ..)`.

**What that loses:**
- The row's `item` is now an id, and every cell reads
  `cx.get(store.issues, &id)`.
- The entry-writing rows and the per-row updates (1.3M instructions against
  8M per edit) are gone. Only the board and the dashboard could use them.

**Fix:** give the pick closure `&Ctx`, as `filter_map`'s rule already gets.
The selection then reruns when the cells it reads change.

### M5. Another window can't see the app's data
**Where:** `detail.rs`, "Open in window".

Each window has its own reactive root, and the store's collections belong
to the main window's root. The issue window can only get a copy taken when
it opens (`window_view(snapshot)`). Sharing live data means a `HostCell`,
which notifies as a whole value: any change to any issue would rerun every
reader, with no per-key updates.

**Fix:** collections owned by the app rather than by one window's root
(app-level `keyed()`), readable from any window.

## Minor

1. **`Keyed` isn't re-exported** (`model.rs`). Naming it in a struct needs a
   direct dependency on the original engine, and the `'static` in
   `Keyed<'static, ..>` is engine detail. `Input` and `Derived` are
   re-exported from `craft_ui::rx`.
2. **A selection has no length limit** (`dashboard.rs`). "The 8 most recent"
   is a hand-written derive over all issues instead of `cx.sort_by(..)`
   with a `.take(8)`.
3. **`Select` shows `Display`** (`issues.rs`, `detail.rs`, `new_issue.rs`).
   Options whose label differs from their value need a newtype each:
   `Assignee(u32, String)` and `ProjectOption(u32, String)`. Something like
   `.items_labeled([(value, "label")])` or `.label_with(|v| ..)` would avoid
   them.
4. **`Progress` takes 0 to 100** (`dashboard.rs`), while other proportions
   (opacity, ratios) are 0 to 1, and the type (`f32`) doesn't say which.
   Passing a fraction draws an empty bar.
5. **`theme()` returns `Rc<Theme>`**, and `with_accent(self)` consumes, so
   `set_theme(theme().with_accent(c))` doesn't compile. It has to be
   `(*theme()).clone().with_accent(c)`.
6. **Token names differ from the shadcn set** the kit otherwise follows:
   - there's no `Card` (`Popover` is the nearest surface);
   - `Destructive` is called `Danger`.
7. **`Tag` variants are `ButtonVariant`s**, so a computed variant needs a
   `match` over `.danger()` / `.warning()`, or the `ButtonVariant` import.
8. **No error state in `Resource`** (`dashboard.rs`). It's fine to model
   `Result` in the value, but the app combines `value` and `pending` by hand
   to tell loading, failed and loaded apart.

## Performance observations

Measured in `Harness`, release build:

| action | result |
|---|---|
| mount and first frame | 3.8 ms |
| open the issue list (240 rows of about 7 elements) | 28.5 ms, nearly two frames |
| open the board (240 cards) | 24.1 ms |
| search keystrokes | 0.1–5 ms; work is proportional to the rows that change |
| move one board card | 4 ms, but repaints 812 elements and recomputes 14,473 layout producers |

The card move reflows every column with `flex_1`, and B2's axis confusion may
contribute to that.

## What worked well

- **State:** `cx[h]` reads and writes, derived values, and `cx.resource` for
  async with retry. The async flow was about fifteen lines, including a
  failing fake server.
- **Entry rows:** where a `Selection` fits (the board, my-issues, projects),
  `cx[item].status = s` in a handler and per-row updates worked first time.
- **Testing:** `Harness` with typed ids. Eleven flow tests cover every
  screen, dialogs, shortcuts, async timing (`advance`) and the window
  request, and run in 0.12 s.
- **Dialogs, toasts, validation:** a derived `problem` value drives both the
  error text and the disabled Create button.
- **Shared styles:** `style()` plus `.refine_style(card())` kept the cards
  consistent.
