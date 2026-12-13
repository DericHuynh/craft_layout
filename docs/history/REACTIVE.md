# Moving craft_ui onto craft_reactive

> **Historical.** Plan of 2026-12-02 to move craft_ui onto craft_reactive. Superseded: craft_ui moved onto craft_planes (`PLANES.md`, here).

Status: planned (2026-12-02). Decision: per-mount state lives in **child
scopes** in craft_reactive (user, 2026-12-02), reversing the engine's "no
child scopes" rule (`reactive/DESIGN_LOG.md`). Written from the code: some
docs (`ComptuationEngineDesignDoc.md` §4, §16; `SCOPES.md`) describe APIs
that were since changed, so each phase checks the code first.

## Where things are

| | craft_ui today (`ui/src/reactive`, 5.6k lines) | craft_reactive (`reactive/src/lib.rs`, 2.9k lines) |
|---|---|---|
| Permission | ambient, thread-local runtime | explicit: `&mut Cx` writes and creates, `&Cx` reads (tracked in rules) |
| Reads | `signal.get()`, `memo.with(..)` | `cx[h]` |
| Writes | `signal.set(v)`, batched to the next `flush` | `cx[h] = v`, `cx.set(h, v)`, in a transaction |
| Evaluation | push, Solid 2.0 scheduler (`sched.rs`, Verus) | lazy pull with cutoff; rules 1-4 proved (`reactive/verus`) |
| Lifetimes | `Scope<'a, 'p>`, `&'a` handles, child scopes, erased storage freed after the flush | one brand `'s` for the root; nothing freed but effects and unread family members |
| Lists | `for_each(each, key, row)`, rows are child scopes | `keyed`, `filter_map`, `project`, `family` |
| Async | `async_value`, `task`, `Action`, `Optimistic` | `resource`, `task`, `is_pending`, `latest`, `loading`, `catch` |

The element graph (`ui/src/graph.rs`), its layout tree (`craft_layout::LayoutTree`)
and its style records are not reactive values: views send `graph::Command`s,
and a scope's cleanup sends `Command::Remove` for the elements it made
(`view/flow.rs`, `view/mod.rs`). Style bindings (`.reactive(..)`,
`.container_query(..)`) are closures the element keeps.

## Shape (from `ui/mvvm-sim/FINDINGS.md` (removed; in git at 87c30e7), 2026-12-02)

Simulated apps on the engine with scopes settled the API: components are
`fn view<'b>(cx: &mut Ui<'b>, ..) -> View<'b>` with `Ui<'b>` its own type;
ViewModels are structs of cells made in the screen's scope, with methods
taking `&mut Ctx`; a coordinator owns navigation and makes each screen's
ViewModel in the screen's scope; services come in an explicit `Deps`
struct. Open gaps it found: `show`/`switch` passing the matched payload,
list rows receiving their item, scope-owned collections and resources, and
a ViewModel test harness (`test_scope`, `with_ctx`).

## App architecture: a ladder, not MVVM (user decision, 2026-12-02)

From the simulations (`ui/mvvm-sim/FINDINGS.md` (removed; in git at 87c30e7)) and what developers ask for
elsewhere (SwiftUI after `@Observable`, Solid stores, Angular's signals in
services then SignalStore, Compose's "state down, events up", the cost of
TEA and TCA at scale): with fine-grained cells a per-screen ViewModel that
copies the model is ceremony that goes stale. craft_ui's guidance is a
ladder; each step only where the one below is not enough:

1. **Local UI state** in the component's own scope (a draft, an open menu).
2. **Feature stores**: a `#[derive(Model)]` struct of cells with action methods and
   derives, at app or route scope, passed in the explicit `Deps`; the
   actions are its only writers. Most screens bind to these directly.
3. **A query cache for server state**: keyed resources with staleness,
   deduplication and invalidation (on `resource`), so reopening a screen
   does not refetch and devtools can show each query.
4. **Messages at boundaries** that need history (undo, sync, audit):
   recorded as data, still applied as targeted writes.
5. **A ViewModel only for heavy presentation logic** (a wizard, an
   editor): derives and actions over the stores, never a copy; only the
   screen-level component sees it.

Coordinators are routes or stacks of cells and the functions that change
them; they do not own ViewModels.

## Phases

**R1. Child scopes in craft_reactive.** *Done* (`reactive/src/scope.rs`,
`tests/scopes.rs`, DESIGN_LOG 37), with `Cx::enter` to re-enter a scope from
its handlers, scope-owned `keyed`/`family`/`filter_map`/`resource`
(DESIGN_LOG 40) and the Verus models of slots and disposal (DESIGN_LOG 39).
As planned: `cx.scope(|cx| ..)` runs a build
closure higher-ranked over the scope's lifetime `'b`, with a scope context
whose creators hand out `&'b` handles (inputs, derives, effects, cleanups,
allocations, collections, nested scopes) and whose reads and writes reach
every ancestor's handles. `cx.dispose_scope(scope)` disposes inner scopes
first, runs cleanups, disposes effects, unlinks and frees nodes, then frees
memory, at the end of the transaction (a row's own handler may dispose its
row). `Index`/`IndexMut` take a handle of any reference lifetime. Tests:
compile-fail for escapes (to a parent, to a sibling, out of the build),
disposal order, reuse of freed ids, a handler disposing its own scope;
Miri; fuzz against a from-scratch reference. Verus: extend the queue model
with removal, or record why the existing proofs still apply.

**R2. The craft_ui kernel on craft_reactive.** *Started* (2026-12-02):
`src/rx` mounts the new API into the same element graph beside the old
one: `Ui<'b>`/`Sub<'b, 'p>` contexts, `div`/`text`/`label`/`button` with the
usual style builders, click handlers, `show` and keyed `each` as child
scopes, `enter`; handlers are engine nodes called by id (redesign 4,
below), so a scope a handler disposes needs no pinning. `tests/rx_slice.rs`: counter, branch state, self-deleting rows
freeing their elements. Since then: every handler kind, reactive style
(`style_with`) and focus; the simulation's redesigns adopted (handlers,
effects and task completions run in their own scope's `Ui<'b>`; one
`keyed` primitive whose rows get `Row { cx, item }`, with `when`, `show`
and `each` on it; ViewModels can be one model cell); the root's tasks
polled in `app::settle` (`Cx::poll_delivered`). The `Row` argument works
around a rustc limitation that neither Polonius nor an explicit closure
binder lifts (`ui/mvvm-sim/FINDINGS.md` (removed; in git at 87c30e7)). Then: hover, focus and
active styles (cells the element's own handlers set, read by its style);
a waker for the root's tasks (polled only when started or woken); and
`Ui::animated`, a rule over a root clock cell that `app::settle` writes,
with the old module's verified easing (`tests/rx_slice.rs`, 7 tests).
Then ids under scopes (`id_scope`, `view(component)`; rows mounted
later keep their scope) and sequence item styles (`.item(child, |it|
it.flex_1())`), `row`/`column` (9 tests). The element layer R2 needs is in
place; next is porting components one by one (R3/R4), starting with the
ones the gallery's first page uses. As planned: Replace `ui/src/reactive`
with a thin layer over craft_reactive: the app's `App`, the frame loop's
transactions, tasks and timers through `Cx::task`, context (`provide`),
and the erasure of what views keep (element handlers) tied to scope
disposal. `sched.rs` and its proof root retire with it.

**R3/R4 progress (2026-12-02).** Elements gained `role`, `aria_label`,
reactive `state(..)` and a recipe's `look`. Ported: `Button` (variants,
outline, sizes, compact, disabled and selected following cells), checked
against the old one in `tests/rx_components.rs` (same size from the same
recipe, clicks, disabled blocks clicks and is announced). Recipes are the
kit's until the new API has a way to install one for a subtree. Then
`Label`, `Kbd`, `Tag`, `Separator` (each the same size and text as the old
one, side by side). Then
`Checkbox` bound to any writable cell (an input or a model's field; the
same size as the old one, toggles, announced checked, disabled blocks it),
with an `icon` element (`IconKey` paths through `graph.set_icon`). Then
`Switch` (same size as the old one) and `RadioGroup<V>` over a cell of
`Option<V>`, with arrow keys. Then element refs (`cx.node_ref()`, a cell
holding the element while mounted) and reactive `tab_stop`, so the radio
group moves focus with the choice and is one Tab stop, as the old one.
Then `Badge` (count following cells, dot, icon;
the same size and mark as the old one), with out-of-flow children
(`.overlay(child, |at| at.top(..).right(..))`). Then layout outputs as cells (`cx.bounds_cell()`,
`.bounds(cell)`: written after each layout that moves the element, so a
container query is a rule) and `TextInput` (editor state in scope cells;
typing, word moves, selection, clipboard, composition, grapheme deletion,
undo and redo; the host's editing calls reach the focused new-API field
when no old one is active; same size as the old field;
`tests/rx_text_input.rs`). Then overlays: `portal`, `.anchored(ref,
placement, gap)`, `.centered()`, `.on_dismiss(..)` (Escape and outside
presses), `.modal()` (focus trap); `Popover` (anchored below its trigger,
fresh content each opening, closes on Escape, outside press and trigger)
and `Dialog` (centered at the old width, named, focus inside, closes by
Escape, close button and backdrop). Entrance and exit animations are not
ported yet (the old `presence`). Then `Progress` (a range following cells,
announced), `Alert`, `Link` (a checked `Url`, announced with its
address), `Empty`, `GroupBox`, `Avatar`; elements gained `aria_value` and
`href`. Each is the same size and text as the old one. Then `TabBar<V>` (click and
arrows, skipping disabled tabs, focus following, one Tab stop),
`Collapsible`, `Breadcrumb` (same size and text as the old one). Then `with_tooltip`
(a delay task in the element's scope; shown above it, hidden on leave)
and `Slider` (arrows, Home and End, clicks, announced as a range). Then `PopupMenu`
and `DropdownMenu` (focus scope, arrows over enabled items, checked
items, closes on choose, Escape and Tab). Finding: an item's action is
written in the scope that built the menu but runs from a click in the
panel's child scope; the scope types differ, so the menu re-enters the
defining scope (`enter`) to run it, which is what ownership says. Then
`Select<T>` (combobox and listbox, skips disabled options, marks the
choice), `ContextMenu` (elements gained `anchored_at(point cell)`; the
menu panel is shared with `DropdownMenu`), `Accordion<V>` (one or many
open, bodies in their own scopes; same size as the old one),
`Pagination` (pages as an `each` keyed by page; buttons in row scopes
write the page by re-entering the owner, the same finding as menus),
`DescriptionList` (same size and text as the old one). Not yet: the old
pagination's refocus when the focused page button leaves the window.
Then
notifications as a feature store (`Toasts::new(cx)`, `push`/`dismiss`
from any handler, `toaster(toasts)` in the corner; each toast's autohide
is a task in its row's scope, so closing it early cancels the timer, and
it waits while the toaster is hovered) and `spinner()` over a new paint
element (`Element::paint(|cx, canvas, bounds| ..)` repaints when a cell
it reads changes; `rx::time(cx)` is the tracked clock); it paints the
same paths as the old one. Not yet: toasts' fade in and out (needs the
presence work in R2). That finishes the kit list; next is the gallery
(R4).

*Redesign 4 built (2026-12-02): handlers are engine nodes.*
`Scoped::handler(|cx, &E| ..)` makes a handler its scope owns and returns
a `HandlerId<E>`, plain data with no lifetime; `Cx::call(id, &event)` runs
it inside its scope and a transaction, and an id whose scope has ended
(its slot's generation moved on) does nothing. The `rx` layer registers
every element handler, dismiss callback, layout-output writer and the text
field's host bridge (copy, cut, paste, composition, caret) this way; the
graph keeps an owned table of closures over ids (`graph::Held::Owned`)
instead of pointers into scope memory. Removed: `Cx::pin`/`unpin`, the
`Hold` pin of the new root, the `rx` layer's use of `reactive::attach`,
the cleanup-ordering argument for its handlers. The `attach` module and
`Hold` stay for the old API until R5 ports its last users. A handler that
disposes its own scope runs to the end on valid memory (the engine frees
scope memory after the outermost transaction); its element's later
handlers in the same dispatch are stale. Tests: `reactive/tests/scopes.rs`
(runs in its scope, stale id inert, self-disposal, a reused slot ignores
an old id; Miri clean), `tests/rx_slice.rs`
(`a_handler_that_removes_its_element_leaves_the_rest_stale`).

*Redesign 5 built (2026-12-02): layout outputs as cells.* After each
layout the frame writes, through handler ids: an element's bounds
(`.bounds(cell)`), its place in its scroll container's content
(`.bounds_in_content(cell)`, which scrolling does not change), and a
scroll container's offset (`.scroll_offset(cell)`, also `scroll_y`,
`scroll_x`, `scroll_both`). The offset is an input: writing it scrolls,
clamped by the graph, and the clamped value comes back. Scroll-to-item
(sheet row 35) is one write, `cx[offset] = (0.0, cx[row_place].y)`;
anchoring on prepend (sheet row 34) is an effect over the anchor's place
in the content that moves the offset by the change; a responsive layout
reads its bounds cell (what a container query did). Finding: a rule that
mixes the measured bounds with the offset cell feeds back (the offset
written by the app takes effect before the bounds catch up), so content
positions are their own output. Fixed on the way: a keyed region mounted
new rows last and never reordered them; rows now follow the items' order
(`keyed_rows_follow_the_items_order`); row item cells are updated by
handler id too. Tests: `tests/rx_layout_cells.rs` (3). `container_query`,
`bounds_signal`, `ScrollHandle` and the virtual list's measurement
effects are old-API and go with it in R5; the new layer has no virtual
list yet. Raw pointers left in `rx`: the root clock cell and the
`Sub`/`Ui` reborrows (same layout, lifetime casts), `new_unbranded`.

*R4 started (2026-12-02): the gallery.* What its pages use that the new
layer lacked, by count: localized messages (116 `msg`), then preferences
(density), `Toggle` and `ButtonGroup`, `Skeleton`, `Sheet`, `HoverCard`,
icons in buttons and tabs, a virtual list (the 10,000-row page), async
data (`async_memo`, `try_async_memo`, `optimistic`), keymap actions, and
`switch` (a `keyed` over the page enum). Done so far: `rx::msg(m)` (a text
node carrying the message's key, so `Role::X.named(Msg)` finds it in any
locale and the identity locale shows the key; `msg_text` for builders
that take a string; `Button::message(m)`), and preferences (`rx::pref(cx,
key)` tracked through a root version cell that `choose_pref` bumps on the
next settle pass, after the old runtime's write lands;
`Element::when_pref(key, f)`). Tests in `tests/rx_slice.rs`.
Then: `Button::icon` (icon buttons size as the old ones), `Toggle` (a
ghost button selected while its cell is on), `ButtonGroup<V>` (joined
buttons, optionally choosing a value), `skeleton()`, `Sheet` (the
`Dialog` seated on an edge), `HoverCard`, message and icon tabs
(`message_tab`, `icon_tab`, `pill`, `segmented`), each against the old
one. Async data is `Ui::resource(key, fetch)`: a value cell and a pending
cell; each fetch a task in a child scope, so a newer key cancels the one
in flight, and the last value stays while the next loads; `reload`. An
optimistic update is a handler writing the cell before its task lands
(no `optimistic`/`action` primitive needed). `rx::virtual_list(cx, count,
estimate, row)` mounts a window over cells (offset, viewport bounds,
measured heights) with the verified `window` and `anchored_offset`;
scroll-to-row writes `virtual_list::top(cx, tops, i)` to its offset
(`tests/rx_virtual_list.rs`; the anchoring test fails, 130 px for 100,
with the anchoring rule off). Then keymap actions: `Element::on_action`,
`PopupMenu::action_item` (shows the bound shortcut, runs the action),
`rx::run_action`; actions requested from a handler run on the next settle
pass (the root is busy during a handler), once focus is back from the
closed menu.

Pages move one at a time through `rx::island(|cx| ..)`: an old-API view
that hosts a new-API view in its own scope and ends it when the old view
goes (a `switch` case). Ported: Lists (virtual list, filter, density
preference) and Overlays (popover menu, tooltips, hover card); the
gallery's tests pass unchanged (identity locale, 10,000 rows, the menu,
no text overlapping at five widths). On the way: `Button::dropdown_caret`
and `Button::tooltip` (an icon button's name), `Tag::message` and its
variants, the card helpers in `gallery/src/ui.rs` (`ui::rx`); fixed: the
new `Avatar` showed its initials as plain text, not
`KitMessage::Initials` (the identity test caught it). Then Dashboard (a
responsive grid as a rule over its bounds cell, animated tiles, a painted
chart, a dark card) and Data (people and the flaky request as resources,
the like optimistic). On the way: styles follow the window's theme (a
root version cell bumped on the next settle pass after `set_theme`; only
elements whose style uses theme tokens track it, so fixed styles stay
effect-free), `rx::with_theme(make, view)` for a subtree's own theme
(carried into rows mounted later, as id scopes are), `rx::grid()`,
`Button::loading`, and `rx::{Derived, Input, HandlerId}` re-exported.
Fixed: a button's message label wrapped (squeezed to 9 px at 390 px
wide; the overlap test caught it). Finding: a branch that matches on a
cell's case must be keyed by the case (`keyed(|cx| vec![(case, v)], ..)`),
since `when` keeps its row while the payload changes; a `switch` over an
enum's cases would say this directly (escape hatch 2 in
`ui/mvvm-sim/FINDINGS.md` (removed; in git at 87c30e7)). Then Controls (controlled and indeterminate
checkboxes, message-labelled switches found by key, compact pagination,
`AlertDialog`, breadcrumb icons and a following current step,
`Button::label_with`, `Caption` for plain-or-message labels), Tasks (the
store is a cell the shell owns and passes in; a row's delete button
shows on hover or focus through cells its handlers set) and the shell
(`rx::app_island`; pages stay mounted once visited; the narrow top bar
from the shell's bounds cell; the strip as a branch mounted while
narrow, since item order is not reactive yet). **The whole gallery now
runs on the new API**, its tests unchanged and passing, wasm building.
Fixed on the way: regions mounted their rows inside a real box, which
added a gap in a row and broke `w_full` children (the narrow strip
overlapped the brand); rows now mount into the parent before a
`NodeKind::Anchor` marker, as the old API does
(`a_region_adds_no_box_of_its_own`, which fails with a box). Left in R4:
desktop and wasm hosts' examples, then R5 (the 52 old test files).

*R5 started (2026-12-02).* Tools: `Harness::rx` and `WebApp::rx` mount a
new-API app; `craft_ui::prelude` is the old prelude without its
runtime and view builders; a port script (rewrites the prelude, the
harness calls, `Div` types, `into_view`, and `text(..)` by argument:
literals and `format!` to `label`, `msg(..)` unwrapped). The new layer
gained what the ports needed: `text` and `label` and `msg` return
styleable text elements (`msg` carrying its key), `From<&str>`/`String`
for views, `children(iter)`, `out_of_flow`, the `overflow_*_scroll`
names, and the old `FluentBuilder` (`when`, `when_some`, `map`).
Ported, passing: insets, late_font, scroll_clip, wrap_lines, hit_slop,
contour_spacing, grid_align, follow_shape, sticky, touch, corner_shape,
canvas_layers, avoid_corners, fonts, colors, mirror; shapes and
wire_codes use no view API. Waiting: recipes_more (recipes installed per
subtree, open in R2). Then: style conditions on the graph's state in the
new layer (`when_state`, `group`/`group_hover`/`group_focus_within`,
`peer`, `container`/`when_container`, layout facts; which hold is one
cell per element, written by the post-layout sync through a handler id,
with the old evaluator), so container queries need no separate API;
`text_spans` (rich text, re-resolved on theme switches); `AnyItem` (an
element's items take every capability, since elements are not typed by
arrangement: `col_span` on a grid's child); `HostCell` (a value the host
sets from outside, as `HostSignal` was). A second script pass rewrites
old signal code (`signal` to `input`, `get`/`set` to `cx[..]`, closures
to `|cx|`). Ported since: text_spans, concentric, gap_rules, core (its
store, async loading and error boundary rewritten on `each`, `resource`
and a `Result` value with a retry). Left: 28 files, the rest needing hand
ports of old reactive code (`root` plus `Harness::mount`, old components
by path, context lookups, `HostReader`).

Then: kit part ids (`Element::part`: under the nearest ancestor with an
id, or in a portal its owner's, as the old `IdSpec::Part`; the dialog's
close button, the menu's panel and the listbox are parts again);
`aria_label_message`; `Harness::rx` mounts the app as the window's content
(before the overlay layer), so actions with nothing focused reach it;
each layout output is written at most once a frame (`app::settle`), the
rest waiting for the next with a frame requested, so a size that follows
its own bounds grows a frame at a time as in the old API instead of
looping in one pass (`feedback.rs`). A third script pass turns
`HostSignal` code into `HostCell`. Ported since: ids, semantics, keymap,
feedback, field_trial, hidden_layout, layout_rotate. Left: 22 (dx_probe
and scoped_context use context lookups; text_lines, dx_hazards, a11y,
grid_areas, editing, inheritance, switch, design, developer_feedback,
memory, intl, flex, conditions, strings, motion, engine_claims,
transforms, repaint, kit; recipes_more waits on per-subtree recipes).
Then text_lines and memory. Fixed: `Harness::rx` never ended its app's
scope, so each harness's app stayed alive in the thread's root after the
harness dropped; it now ends it on drop (the memory test caught it).
Bytes per element against the old API (same test, release): styled div
1453 vs 1405, text 2294 vs 2054, div with id 394 vs 346 (empty div is
noisy in both); the per-element memory goal is not met by either. Left:
dx_hazards, a11y, grid_areas, editing, inheritance, switch, design,
developer_feedback, intl, flex, conditions, strings, motion,
engine_claims, transforms (mostly `root` plus `Harness::mount` with
state driven from the test body, to move onto `HostCell` or handlers),
repaint, kit, dx_probe and scoped_context (context lookups),
recipes_more (per-subtree recipes); missing in the new layer for them:
per-subtree theme edits and layout defaults (`with_theme_edits`,
`with_layout`), `switch`/`content`.

Then context in the new layer: `rx::provide(value, view)` and
`rx::context::<T>()` (owned values a subtree shares, the nearest winning,
carried into rows mounted later and portals); `with_layout` (layout
defaults as a provided value, read when an element mounts);
`with_theme_edits` (an edit over the theme the subtree inherits);
`components::with_recipe::<C>` (a recipe installed per subtree, consulted
by the components' look lookup: an R2 item closed). Scope-borrowed
handles are not provided by type: they are passed as arguments (the
ladder's explicit dependencies); `scoped_context.rs` now tests that and
owned-value context. `rx::button()` is a real button (role, focusable,
pointer) as the old one; an icon-only `Button` is named by its icon
(`KitMessage::Icon`) without a tooltip; `aria_label_message` names with
the plain text (no isolate marks). Ported since: scoped_context
(rewritten), dx_probe (rewritten on the new API), recipes_more, a11y.
Left: dx_hazards, grid_areas, editing, inheritance, switch, design,
developer_feedback, intl, flex, conditions, strings, motion,
engine_claims, transforms, repaint, kit. `inheritance` and `design` test
the full inheritance modes (`Inherit::From`, `Nearest` with lookups,
offering, scopes) for themes, recipes, strings and icons: the new
context needs the old `crate::inherit` nodes carried in it to port them.
Then grid_areas and flex, with two more script passes: a `root` block
that builds a view and mounts it becomes a `Harness::rx` closure that
builds it (a new-API element belongs to the scope it mounts in, so it
cannot be built outside and moved in), and signals the test body sets
become `HostCell`s hoisted before the harness and cloned into it (cloned
outside the closure: a closure in a block expression loses the
higher-ranked signature its scope needs). Left: dx_hazards, editing,
switch, developer_feedback, intl, conditions, strings, motion,
engine_claims, transforms (signals read outside rules, the old
`switch`/`content`, `virtual_list` by its old name, `msg_part`, old
components by path), inheritance and design, repaint, kit.

Then the inheritance system in the new context. The old lookup of
strings, regions, icon sets and recipes (`ambient_context_value`) reads
the new context first; `rx::with_strings`/`with_strings_as`,
`with_region`, `with_icons`/`with_icons_as`,
`components::with_recipe`/`with_recipe_as` provide the same
`crate::inherit` nodes the old installs build, over what the new context
has above, with their children built inside; the components look up
their style through `recipe::ambient_look`, so recipes layer. A subtree
theme is a maker of its inheritance node built from the window's theme
now, so `Inherit::From`, `Nearest` (Parent, Offering, Scope) and offering
work, and an edit over the window's theme follows a switch (the elements
under it track the theme). `env::refine(env::Design, ..)` provides a design's parts as
a scope `Lookup::Scope` finds. `rx::msg_part` (a message's tooltip or
access key) and `Button::message` taking the message's tooltip. The
`with_*` functions take a children closure, built inside. Limit found:
the new context is there while views are built, not when a rule runs
later; a rule that reads `theme()` after mounting reads the window's (the
inheritance test now checks what is painted instead). Ported: intl,
inheritance, design. Left: dx_hazards, editing, switch,
developer_feedback, conditions, strings, motion, engine_claims,
transforms, repaint, kit.

Then conditions. `Element::state` takes any state key: a kit state (also
announced) or the app's own (`Names<kind::State>`, sent as a state bit), with
`checked`/`selected`/`expanded`/`disabled` shorthands; `when_pref` is a
graph condition again (re-checked after each settle, named in the
inspector); the inspector's layers are recorded (`base`, `reactive n`,
`when Hover`, `when <condition>`). Fixed: `rx::Element` was 2304 bytes
(three hover/focus/active refinements inline) and `look(..)` set all
three even when the recipe styled none, giving every kit element state
cells and handlers it did not need; they are boxed and set only when
styled, and the builder is under 1024 bytes (checked beside the old
`Div`'s 1176 in `conditions.rs`). Then engine_claims (25) and strings
(10). Fixed on the way: focusable elements showed no keyboard focus ring
(the focus indicator's recipe now applies on focus-visible, as the old
API's); `Button` built its look from the kit's recipe directly, past
installed recipes; `AlertDialog`'s OK was plain text, not found by its
message; `Button::icon` takes any `IconKey` (an app's own icon, named by
its message). Then switch, with `rx::switch(key)`: one element whose
style is refined by the active case's (`case(k, grid()..)`,
`case_or_default`), shared children placed in written order and never
remounted, their item per arrangement (`SwitchItem::on::<Grid>(..)`), a
case's own children kept mounted and hidden while it is not active, and
content cases (`content_case`, a router's pages) kept with their state
or, with `unmount_hidden`, built again each time they show. This is the
`switch` over an enum's cases that escape hatch 2 asked for. Then
editing, with a read-only field mode and
`rx::components::selectable_text` (select and copy, no caret, no edits).
Fixed: a press or drag in a new-API text field never placed the caret
or selected (the text's position was asked of its box, not its text
node). Then motion, with `show(when).presence(motion).then(|Row { presence, .. }| ..)`:
the branch stays mounted while it leaves, its `Presence` easing from 1 to
0 over the motion token (none under reduced motion), `leaving(cx)` true
from the moment it closes; showing it again turns it around where it is.
`Element::inert(|cx| ..)` makes a subtree take no pointer, focus or
reading. `Dialog`, `AlertDialog` and `Sheet` play their `DialogEntrance`
(slide down, fade, fade and slide, none; a sheet from its edge) as a
fade plus a translation, backwards on the way out, inert while leaving;
the dialog's defaults are now the old one's (480 wide, 96 from the top;
`centered()` for the middle, which `AlertDialog` uses). Menus fade on
`Motion::Fast` and go inert at once; toasts fade in on `ToastEnter` and
out on `ToastExit`, `dismiss` marking them leaving (their autohide counts
from the end of the entrance). `Ui::animated_with` (a duration read when
the target changes) and `animated_from` (a start, and a duration by
direction) back these. Fixed: a tween started from a timer landing
mid-advance took the time from before the advance (the animation clock
is set at its end); it now takes the reactive time. Then the last five
files, which finish the test ports (every old test file now runs on
`rx`, the same tests by name and count):

- dx_hazards. `keyed` keeps a row per occurrence of a repeated key (it
  dropped the repeats).
- developer_feedback, ported as written.
- transforms. `Element::transition(props, motion)` eases a style change as
  the old element's did: the whole style is resolved in the rule, eased
  last, and the rule reads the clock only while easing.
  `Button::on_click_event` (to stop a click reaching the parent).
- repaint, with the wasm demo's showcase ported to `rx` (the browser demo
  runs on it; `export_app!` takes it through `app_island`).
  `HostCell::update`.
- kit (GPUI-Kit's 109 component tests). Missing behaviour, added to the
  `rx` kit: an accessibility label on checkboxes and switches; a
  standalone `Radio`; disabled sliders, radio groups and selects; slider
  `min`/`max`; tab bar `prefix`/`suffix`; `Dialog::on_close_request`
  (a veto every close path asks, with its `CloseReason`) and `keyboard`;
  `AlertDialog` as `Role::AlertDialog`, its backdrop keeping it open and
  Escape cancelling (`on_cancel`, `cancel_text(None)`); menu items with an
  icon, a shortcut hint and a name (`MenuItem`, `PopupMenu::entry`); Down
  on a dropdown's trigger opens it; a select's search field, its items
  following a cell (a choice that leaves them is cleared), its value read
  to assistive technology (`Element::aria_value_text`); named toasts
  (`dismiss_named`, `ToastId::Named` parts), a toast's close button as
  `<toast> / Part::Close`, and `len` counting a toast until it is gone;
  pagination's ellipsis named by the page it jumps to, keyboard focus
  following it to that page (`Button::part`, `Button::node_ref`).
  Engine-side: a disabled control takes no focus (`Graph::takes_focus`, as
  in HTML); `ElementRef::is_focused` reads the window when the element has
  no old state signal; a tooltip shares its element's ref slot instead of
  replacing it.

Then the rest of R4/R5 outside the craft_ui tests. The GPU tests' scenes
(composite, parity, render) and the field_trial example, `wasm-bench`,
`compare-gpui`'s craft side and `examples/counter.rs` are on `rx`; the
gallery's hosts (GPU tests and examples, difftest, desktop, the gallery's
own tests) run `craft_ui_gallery::app` through `Harness::rx`/`WebApp::rx`,
and `craft_ui_desktop::run` takes an `rx` app. Fixed: an `rx` element
registered its removal before its children's, so its children went first
(cleanups run newest first); a closing dialog then lost the effect layers
below it before its own removal and the whole canvas repainted instead of
recompositing. An element now goes before its children, its subtree at
once. `render.rs`'s damage test stepped through a fade that now
composites without repainting; its steps now repaint (focus moving in the
popover).

Benchmarks on the `rx` gallery (2026-12-02, `gpu/examples/frame_timing.rs`,
against `COMPOSITOR.md`'s table): scroll flat 0.15 ms engine (was 0.13),
7.17 Mpx damage (7.2); scroll composited 0.02 ms (0.01), no damage, 1.6
tiles a frame (1.5); dialog opening flat 0.36 ms (0.29), 9.4 Mpx (9.4);
dialog opening composited 0.10 ms (0.08) and now no canvas damage at all
(was 1.5 Mpx: the old dialog's first and last frames painted flat). Damage
is the same or less; engine time is up about a fifth on dialog frames
(the `rx` style rules and presence cells run beside the old graph). The
Chrome benchmark is the layout engine's and unaffected.

Deleting the old API, in three stages:

- **A. The old kit: done.** Nothing outside `src` mounts an old component
  or view: the `rx_*` tests' side-by-side checks against the old kit are
  frozen in `tests/rx_components.frozen` (each new component still has
  to measure what the old one did; `FREEZE=1` records), and the hosts run
  `rx` apps (`export_app!(app)`, `host::start`, `Harness::rx`,
  `WebApp::rx`). `src/components` keeps only what apps and the `rx` kit
  share: the variant enums (`ButtonVariant`, `AlertVariant`,
  `DialogEntrance`, `CloseReason`, `Edge`, `TabVariant`,
  `GroupBoxVariant`, `DescriptionLayout`), `Size`, icons, `Notification`
  and `ToastId`, pagination's page window, a slider's arithmetic, avatar
  initials and the tooltip delay (6,266 lines to 1,115). The `rx`
  dialog takes its motion from `DialogEntrance::motion`.
- **B. The window: done.** `Harness::rx` installs the graph and mounts
  the app itself; the body's surface follows the theme from an `rx`
  effect (`rx::window_surface`). `Harness::new`/`mount` and
  `WebApp::new`/`mount` are gone, as is the harness's old scope; the
  script crate's headless host and the in-crate tests (graph, web) run
  `rx` apps. Fixed on the way: `rx` mounted a view by recursing once per
  element, so a 20,000-deep tree overflowed a 1 MB stack (the old view did
  not); `mount_view` now works through an explicit list, restoring its
  thread-locals (ids, parts, context) as each subtree ends. The
  breadcrumb's and pagination's landmarks are named by the kit's messages
  (they were plain text, so the identity locale did not find them).
- **C. The old view and reactive modules: done.** `src/reactive` (the
  old signals, scopes, stores, attachments and scheduler), the old view's
  builders (`element`, `flow`, `switch`, `virtual_list`) and `model` are
  deleted. What the rest of the crate shared moved: the UI clock and its
  timers to `tasks` (`sleep`, `now`; `rx` tasks run on craft_reactive's
  executor), an element's text and handler table to `held` (text is owned
  or a literal now, so the lifetime erasure and its unsafe code went),
  and `view` keeps text sources, spans, the item types (`arrange`),
  `ElementRef` and `FluentBuilder`. State the old signals held is plain
  state that `rx`'s version cells follow: the window's theme (`set_theme`
  bumps `rx`'s theme version), preferences and reduced motion (every
  `set_pref` bumps the preference version), and the animation clock
  (copied into the root's clock cell each settle). The graph keeps no
  per-element signals: conditions, `ElementRef` and the `rx` sync read its
  state word, layout facts and bounds directly (`Graph::state_word`,
  `facts_word`, `bounds`), and the old bounds publication went with them.
  Inheritance lookups (strings, recipes, icons, region, layout rules) read
  the `rx` context (`rx::with_context`); the old-view providers
  (`with_strings`, `with_recipe`, `with_icons`, `with_region`,
  `with_layout`, `with_theme`, `with_design` returning old views) and the
  `Scope` installs are gone, the `rx` ones remain. Text editing's host
  entry points (clipboard, input method) go straight to the focused `rx`
  field. Retired with the old runtime, out of the crate and the proof root
  (`proofs/repaint.rs` verifies 358 items, 0 errors): `reactive/sched.rs`
  (the old scheduler), `scope.rs` (the context chain), `notify_rounds.rs`
  (the old bounds delivery) and `keyed.rs` (the old list diff); git
  history has them. `SCOPES.md` describes the deleted API and is history.
  `craft_ui::prelude` keeps keys, events, styles, layout and theme items;
  the view API is `craft_ui::prelude`.

**R5: the phone run (2026-12-02).** The Phone Bench artifact (v12, the
gallery on `rx`) on a Pixel 9 Pro XL, 1008×1870 at dpr 2.25, against v11
(the old view layer) the same day; one run each, so differences of a few
fps are noise. WebGPU as shipped (composited and culled): every scenario
holds the 120 Hz display (107–125 fps, as before); engine time per frame
is up 0.0–0.5 ms (scroll 0.32 → 0.41, list fast 1.46 → 1.92, dialog
open 0.78 → 0.95 ms), the same fifth seen on the host, inside a budget of
8.3 ms; whole-frame CPU p95 is 3.8–6.7 ms (was 3.7–8.1). The 2D canvas
flat (its default) matches v11 within noise (scroll slow 74 fps both,
dialog open 83 vs 89). The 2D composited variant was far faster than in
v11 (scroll fast 15.5 → 110 fps, dialog open 18 → 114), which is not
explained by the port; a second run would tell whether it is the browser's
raster warming. No long tasks in any scenario. R5 is done.

**R2: context for rules that run later (done 2026-12-02).** A rule made
while a view is built (`derive`, `effect`, an element's text, style and
state rules, handlers, task completions) captures the context it was
built in and runs under it each time (`rx::rule`, `Ui::rule_effect`): a
rule in a dark subtree that runs again after mounting reads the dark
theme, and its strings, recipes, icons and region are its subtree's
(`a_rule_that_runs_later_reads_its_subtrees_context`). Capture is an `Rc`
clone, skipped when nothing is provided.

**R1: the Verus model of scopes and handlers (2026-12-02).** Scope, handler,
effect and task generations no longer wrap: a slot whose next generation
would be `u32::MAX` is retired. `reactive/verus/slots.rs` proves that a
stale id never answers once its slot ends, whatever reuses the slot
(DESIGN_LOG 39; in `verus/check.sh`). `reactive/verus/disposal.rs` proves
disposal ends a subtree from the leaves up: no live scope is ever under an
ended one, even mid-disposal.

**R1: scope-owned collections (2026-12-02).** `Scoped::keyed`, `family`,
`filter_map` and `resource` hand out `&'b` handles whose cells go with the
scope: a keyed collection's entries, absent-key flags and driver; a
family's members and rule; a projection's entries, flags and output (its
`Graph::maps` slot is reused); a resource's fetch is cancelled and its count
in its hold released, so a hold it shared still commits. Each frees what it
made over 1,000 scope lifetimes with a flat node count, and each test fails
with its freeing turned off (`reactive/tests/scopes.rs`). R1 is done.

**R3. The view API.** *Done* (`src/rx`: `Ui<'b>`, rules for bindings,
handlers by id, `show`/`when`/`switch`/`presence` as child scopes, one
`keyed` primitive with `each` on it, `virtual_list` on the verified
window; the old API is deleted). As planned: Components take `&mut` scope contexts; bindings are
rules (`text(|cx| ..)`), handlers write (`on_click(|cx, _| ..)`). `show`,
`switch`, `dynamic` become effects that dispose and rebuild child scopes;
lists become an effect over a collection's keys that diffs and keeps one
scope per key (`for_each` goes). `virtual_list` keeps its verified window.

**R4. Components, gallery, desktop, wasm host.** Port every component,
gallery page and example; `TextInput`'s caret, selection and undo history
become scope state.

**R5. Tests and benchmarks.** Port the 52 craft_ui test files and the GPU
tests; rerun the phone and Chrome benchmarks against the numbers in
`COMPOSITOR.md`.

**R6. Layout and style through scopes.** *Done*, as below: an element's
layout node is made and removed by its scope, its subtree in one removal
(parent before children); bounds, scroll offsets and container
conditions are cells the frame writes after layout (`rx::sync_bounds`,
once per frame); reactive style, state styles and transitions are rules in
the element's scope whose result goes to `set_style`, under the context
they were built in. The engines stay as they are. See below.

## Solid 2.0's newer primitives (2026-12-03)

Checked against Solid 2.0's migration guide and cheatsheet:

- **Shared props are cells.** A component that reads a prop in several
  places makes it a cell of its scope once (`cx.derive`), and its closures
  capture the `Copy` handle; an unset yes-or-no prop makes no cell
  (`components::Flag`). Solid's advice: share a derivation through a memo.
  (A prop trait taking a constant, a cell or a closure was tried and
  dropped: a closure passed to it loses its argument type's inference.)
- **`Row::index`** (and `EntryRow::index`): where a row stands, a cell that
  moves with it, as `For`'s index. Rows re-run what reads it only when
  their own place changes.
- **`for_each(|_| 0..count).row(row)`**: rows by position, no keys (Solid's `Repeat`).
- **`show(f).then(ok).otherwise(failed)`** with `f` giving a `Result`: a view boundary (`Errored`,
  errors as values); `Ui::catch` and `Ui::loading` are the value forms.
  Views side by side with no element of their own are `Inner::Many`.
- **`Ui::on_settled(f)`**: once, after the settle that laid the component
  out (`onSettled`), from `pipeline::settle` when it has nothing left to do.
- **`Ui::action(start, done)` and `Ui::optimistic(source)`** (`action`,
  `createOptimistic`), on the engine's (`reactive/DESIGN_LOG.md` 41): an
  optimistic write shows until the action's future has finished and every
  resource reloaded in it has landed, then gives way to the server's value
  in one step. `Resource::reload` inside an action joins it
  (`Cx::join_action`).

craft_ui's `Resource` keeps its own model (a value and a pending flag,
the value shown while the next loads) rather than the engine's held
resource: its tests and pages read "refreshing" from the same rule that
shows the value, which Solid's rules would hold instead.

## Component state from outside (2026-12-03)

A component's state is the app's when it asks for it. Each piece a
component keeps has an optional builder that binds it to a place the app
owns; unbound, the component makes its own cell, as before:

| Component | Bindable state |
|---|---|
| `Dialog`, `Sheet`, `AlertDialog`, `Collapsible` | `new(open)` (`new(model.settings)`) |
| `Popover`, `DropdownMenu`, `ContextMenu`, `HoverCard` | `.open(open)` |
| `MenuBar` | `.open(Option<usize>)`: which menu |
| `Select` | `.open(bool)`, `.query(String)` (search text) |
| `TextInput` | `.caret(usize)`, `.anchor(usize)` (byte offsets) |
| `Rating` | `.hovered(usize)`: the star under the pointer |
| `Toggle`, `OtpInput` | `new(value)` |
| `NumberInput` | `new(value)`: any number (`f32`, `f64`, an integer) or an `Option` of one (`Numeric`) |

The values every component already took (`Checkbox`, `Switch`,
`RadioGroup`, `Slider`, `TabBar`, `Accordion`, `Pagination`, `Stepper`,
`Rating`, `TextInput`) were generic over `PlaceMut` already; those that took
a concrete `&Input` now do too.

**How:** every value-taking component takes `impl IntoBinding<'b, T>`: a
writable place of `T` (an `Input`, a writable derive, a lens over a model's
field, a keyed map's entry), or a `Binding`: `Binding::own(start)` (its own
cell) or `Binding::split(get, set)` (read through `get`, written through
`set`; a setter that refuses a value snaps the control back). When the
component mounts, `cx.place(binding)` gives a `Bound<'b, T>`
(`&'b dyn PlaceMut<'static, Value = T>`), `Copy`, read and written with
`cx[bound]` like any cell, so a component's body is the same whatever the
app bound. (`controlled`, `labeled`'s split form and `controlled_labeled`
are gone: `Checkbox::new(Binding::split(get, set))`.)

**What an app does with it:** read it in a rule (`text(move |cx|
cx[caret])`), observe it in an effect (count openings), write it to drive
the component (open a menu from a shortcut, select a range), or keep it in
its model (`lens(model, |m| &m.settings, ...)`), so the model reflects the
component and survives it. `tests/library_state.rs` does each; the
gallery's editing card shows the field's column in its status bar from a
bound caret.

**Not bound (yet):** focus (use `node_ref` and `ElementRef::focus`), a
number field's draft text, toasts (already a handle, `Toasts`), the
context menu's point (opened from outside it sits at the area's corner).

**Binding to a model's fields:** declare the app's state with `#[derive(Model)]`
(re-exported as `craft_ui::rx::model`) and make it with `cx.model(value)`:
each field is then a handle, written with field syntax.
`Dialog::new(model.settings)`, `DropdownMenu::new().open(model.menu)`;
`cx[model.menu]` reads `menu` and tracks it alone, `cx[model.theme] += 1`
marks only `theme`, and `cx[model]` is the whole value (reading it tracks
every field, writing it marks every field). The granularity is the
app's to choose, at each read and write: a field handle for one field, the
whole for a change every reader should hear (a reset, a load), so an app
decides how fine its reactivity is without declaring anything more. An effect reading
`cx[model].menu` computes again on every write to the model but applies
only when its result changes (`reactive/DESIGN_LOG.md` entries 42 and 43).

## Building apps: the tools the Design page asked for (2026-12-03)

The gallery's Design page (a canvas editor) logged what got in the way in
`FRICTION.md`; each item is now one of these:

- **Writing a record's field by its key** (a handler with no handle to
  it): `let scratch = rx::Scratch::new(); let p = scratch.entry(shapes,
  id); cx[p.children].push(new);` marks `children` alone. The cells borrow
  the scratch and go with it; `cx.entry` keeps its cells as long as the
  scope, so it is for rows.
- **A selection over many rows:** `let selected = cx.which(move |cx|
  cx[doc.selected]);` then `selected.is(cx, &id)` in each row. A new
  selection runs the old and the new row's rules (and any sharing their
  aspect bit, 1 in 64), not every row's, as Solid's `createSelector`.
- **Each `style_with` is a rule of its own:** an element with several
  computes each one's change apart and overlays them in order, so a drag
  that reads `x` and `y` runs the rule that places it, not the one that
  paints it. A rule gets an empty refinement and returns what it sets.
- **Placing an element at insets that follow cells:**
  `placed_with(move |cx, at| at.left(px(cx[x])).top(px(cx[y])))`.
- **Dragging:** `on_drag(move |cx, d| ...)` hears `DragPhase::Start`, each
  `Move` with `d.delta` (pixels since the press), and `End`. The press is
  not passed on, so a frame around a dragged shape does not drag too.
- **Icon buttons:** `Button::icon_only(IconName::Undo, Msg::Undo)`, named
  by the message.
- **Messages passed on twice:** a `#[messages]` enum whose arguments are all
  `Copy` may say `#[derive(Copy)]`.
- **Reading a field that never changes:** a row reads it at build
  (`let kind = cx[s.kind];`), outside any rule, so nothing tracks it.
- **Views that call themselves** (a frame's children, a tree's rows) take
  two lifetimes, the row's and the shared state's:
  `fn shape_view<'c, 'b: 'c>(cx: &mut Ui<'c>, env: &'b Env<'b>, id: u32) ->
  View<'c>`. `View` is invariant in its lifetime, so with one lifetime the
  compiler says a row's `'1` "must outlive `'c`".
- **Effects run owners first:** a round delivers effects in the order they
  were made, so a list's effect disposes a gone row before that row's
  effects run (they may read a record that went with it); a keyed list
  disposes gone rows before mounting new ones.

## Layout and style engines

Both keep per-element state that comes and goes with views, today through
cleanup commands:

- **Layout.** Each element owns a `LayoutTree` node; removal is
  `Command::Remove` from a scope cleanup. With child scopes the element's
  node is owned by the scope that made it, so removing a row removes its
  subtree in one disposal, and layout outputs (bounds, scroll offsets)
  become cells in that scope that the frame writes after layout, read by
  container queries and `virtual_list` without the current per-element
  effects.
- **Style.** Reactive style (`.reactive`, container queries, hover and
  focus states) is closures held by elements and re-run by the graph.
  Each becomes a rule in the element's scope whose result the graph's
  `set_style` takes, so a style that reads a signal re-runs only when it
  changes, and is gone when the scope is.

The engines themselves stay as they are: `craft_layout`'s incremental
solver has its own verified dependency graph and edit seeding, and the
style cascade its own invalidation. They are driven by scope-owned cells,
not rebuilt on craft_reactive.
