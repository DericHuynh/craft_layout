# React Aria, and a collection core for craft_ui built on families

*Research report, 2026-12-17. Read-only on the repo. React Aria facts come from the adobe/react-spectrum source at commit `1f14b1a` (2026-12-17), cloned sparse into `scratchpad/ra/rs`. react-spectrum.adobe.com could not be reached from this session (DNS blocked), so the docs site was not read. GitHub issue titles come from the REST search API. Issue bodies could not be read (403). Line numbers for craft_ui are for `scratchpad/wt/ui`, and for craft_planes are for `scratchpad/wt/reactive/planes`.*

---

## 0. Summary and recommendation

**Copy React Aria's semantics. Do not copy how it is built.**

React Aria (RA) has three layers:

1. A data model: a collection of typed nodes (item, section, header, separator, loader) addressed by key.
2. A state layer: `SelectionManager`, with selection modes and behaviors, disabled keys, the focused key and the anchor.
3. A behavior layer: the keyboard delegate, typeahead, the focus strategy (roving vs virtual), and the virtualizer with its layout.

All of these sit behind a compound JSX API (React Aria Components, RAC). The semantics in layers 2 and 3 are the result of years of screen-reader and platform testing, and they are simply right. We should port them nearly line for line: `select()`, `extendSelection()`, `selectOnFocus`, `disabledBehavior`, `'all'` selection, `getKeyForSearch`, and virtual vs roving focus.

What we should not port is the machinery RA uses to *get* a collection:

- **A fake-DOM second render.** RAC renders the JSX children through a portal into a fake `Document` and copies immutable nodes on write (`react-aria/src/collections/Document.ts:20-32`).
- **Linked-list nodes with no index.** Nodes carry `prevKey`/`nextKey`, and `BaseCollection.at()` throws "Not implemented" (`BaseCollection.ts:257`).
- **Filtering by rebuilding.** Each filter builds a new collection (`BaseCollection.ts:318-326`).
- **A layout that walks every node.** `ListLayout.buildCollection` visits every node on each update (`react-stately/src/layout/ListLayout.ts:378`).

craft_planes already has better foundations for each of these. A collection is data: `Keyed` plus projections. Queries are kept per changed entry (`Selection`, `Groups`). Positions are O(log n) (`Ranked`). Changes come by place (the `Splice` log). Heights come from a prefix-sum tree (`Measured`). Template rows give one compute per site instead of a render function per item. Per-key selection reads change only two rows (`which`).

**On the shadcn question.** Compound children (`SelectGroup`/`SelectItem`/`SelectEmpty`) should not be the source of truth. RAC itself turns its children back into data (that is the reason for the fake DOM). Keep the API data-first. Give shadcn's styling granularity through named parts and builder methods: `.section`, `.separator`, `.empty`, `.option(template)`, and the `style_part(SelectPart::…)` that already exists (`forms.rs:741`). Static sugar can lower to the same data.

**The proposal.** Add a module `rx::collection` with one core that Listbox/List, Select, Combobox, Command, Menu, Tabs, Tree and Table all sit on:

- **`Outline<K>`.** A family-backed flattened order of slots: section headers, items, separators, an empty slot and a loader. It has O(log n) positions and a splice log.
- **`Choice<K>`.** Selection state with RA's exact semantics. Per-row "is selected" is an indexed family, so a change runs only the rows it touches.
- **`Delegate`.** RA's `KeyboardDelegate` interface, implemented over the Outline (list), over Outline + `Measured` (paging), and over a 2-D grid (table).
- **`Focus::{Roving, Virtual}`.** Roving maps to real focus via `ListHandle::focus`. Virtual maps to the `aria_active_descendant` claim that `a11y::relate` already resolves.
- **Template rows** for options. Row state is read through `which` and membership families, and styled with `.when(State::Selected)`. This plays the role of RAC's render props and `data-*` attributes.

**Why now.** The kit currently has six different ways to answer "what's the next enabled item" (§5). It has three focus models, one of which never announces the moved highlight to assistive technology. Every row recomputes "am I selected" on every arrow press. Only one component (Table) is virtualized, and it throws away the O(log n) order it was given. The core removes about 600 lines of duplicated logic and fixes the a11y gaps.

---

## 1. React Aria's layering: what each layer owns

The repo was restructured in late 2026. Sources now live in `packages/react-aria/src/*`, `packages/react-stately/src/*` and `packages/react-aria-components/src/*`. The `@react-aria/*` and `@react-stately/*` packages are re-export shims: for example `@react-aria/collections/src/index.ts` re-exports `react-aria/CollectionBuilder`.

| Layer | Owns | Examples |
|---|---|---|
| **react-stately** | Pure state, no DOM. Hooks that return state objects. | `selection/SelectionManager.ts` (551 lines), `useMultipleSelectionState`, `list/useListState`, `tree/useTreeState`, `virtualizer/Virtualizer.ts`, `layout/{ListLayout,GridLayout,TableLayout,WaterfallLayout}.ts`, `data/{useListData,useAsyncList,useTreeData}.ts` |
| **react-aria** | Behavior and a11y. DOM props for roles, ARIA attributes, keyboard, focus, press and interaction normalization. | `selection/useSelectableCollection.ts` (769), `useSelectableItem.ts` (525), `ListKeyboardDelegate.ts` (389), `useTypeSelect.ts` (185), `collections/{Document,BaseCollection,CollectionBuilder}`, `listbox`, `menu`, `combobox`, `dnd`, `virtualizer`, `i18n` |
| **react-aria-components (RAC)** | The compound JSX API: contexts, slots, render props, `data-*` styling hooks. Composes the two layers below. | `ListBox.tsx`, `Select.tsx`, `ComboBox.tsx`, `Menu.tsx`, `GridList.tsx`, `Table.tsx`, `Tree.tsx`, `TagGroup.tsx`, `Tabs.tsx`, `Breadcrumbs.tsx`, `Autocomplete.tsx`, `Virtualizer.tsx`, `utils.tsx` |
| **@internationalized/*** | Locale data: dates and calendars, numbers, string collation, message formatting. | Used by typeahead (`Intl.Collator`), date pickers and number fields |

**How this maps to craft_ui:**

- react-stately corresponds to craft_planes cells and families plus plain `no_std` state structs.
- react-aria corresponds to element builders (`.role`, `.state`, `.on(KeyDown)`) and `a11y::relate`.
- RAC corresponds to our builder-style components and the `looks`/`recipe` parts.
- @internationalized corresponds to `crate::intl`.

We already have the same separation, except for the middle layer: there is no shared selection, navigation or collection state. Each component re-derives it. That missing layer is the gap.

---

## 2. The collection system in depth

### 2.1 Node model

`CollectionNode` (`BaseCollection.ts`) has these fields: `type`, `key`, `value`, `level`, `hasChildNodes`, `rendered`, `textValue`, `aria-label`, `index`, `parentKey`, `prevKey`, `nextKey`, `firstChildKey`, `lastChildKey`, `props`, `render`, `colSpan`, `colIndex`.

The node subclasses are `ItemNode` (filterable by `textValue`), `SectionNode` (dropped by a filter if it would be left with only its header), `HeaderNode`, `LoaderNode` and separators (trailing separators are trimmed after a filter, `BaseCollection.ts` `filterChildren`).

- The collection is a `Map<Key, Node>` plus `firstKey`/`lastKey`.
- Iteration follows `nextKey`.
- `getKeyAfter`/`getKeyBefore` descend into sections, so navigation flattens the sections.
- `size` counts only items.
- `at()` throws "Not implemented" (`BaseCollection.ts:257`): there is no index access, and every positional question is a walk.

**Worth copying:** the node *kinds*. Item, section, header, separator and loader are exactly the slot kinds we need, together with `textValue` (one string per item, used for typeahead, filtering and the accessible name) and keys that are stable across filtering.

### 2.2 Static vs dynamic, and `items` + render function

- **Static:** JSX children (`<ListBoxItem id="a">…`).
- **Dynamic:** `items={list}` plus a child function `(item) => <ListBoxItem>`.

`useCachedChildren` (`collections/useCachedChildren.ts`) caches the rendered element per item *object* in a `WeakMap`. The cache is cleared when `dependencies` changes. Item ids come from `rendered.props.id ?? item.key ?? item.id`, with an optional `idScope` prefix.

This is the source of a classic footgun. A render function that closes over outside state does not update unless that state is listed in `dependencies`. For example, see issue #6981 "Re-rendering the entire list of elements (ComboBox list)".

Our rules track their own reads, so the `dependencies` concept has no equivalent and should not be copied.

### 2.3 How RAC builds collections: the fake DOM

`Document.ts:20-32` explains the design: "It works by rendering the React tree into a Portal to a fake DOM implementation… Each mutable fake DOM node owns an instance of an immutable collection node. When a fake DOM node is updated, it queues a second render for the collection… Collection nodes are lazily copied on write… the new immutable collection is finalized… then frozen."

`CollectionBuilder` (`CollectionBuilder.tsx`) renders the children inside a `<Hidden>` portal into that document. It subscribes via `useSyncExternalStore`, and gives the frozen collection to a render-prop child. `createLeafComponent`/`createBranchComponent` give each RAC component two renders: one into the fake document (which records props and textValue) and one into the real DOM.

**Costs:**

- Every collection renders twice.
- Each update does a copy-on-write clone of the changed nodes plus a `new Map(keyMap)` (`BaseCollection.clone`).
- Suspense, Activity and hidden-subtree interplay generates a long tail of edge cases. `Document.ts:384-440` handles `display:none` and hidden ancestors. Issue #5734 "RAC Collection not updated properly when all items removed" and #8740 (a TagList inside a ListBoxItem crashing in a loop) are examples.

**Why it exists:** React gives no other way to let JSX *children* (with context and composition) define data that has to be known before the real render (counts, virtualization, keyboard navigation). A Rust builder API has no such constraint: the data is already data.

### 2.4 SelectionManager (react-stately/src/selection/SelectionManager.ts)

- **`selectionMode`**: `none | single | multiple`.
- **`selectionBehavior`**:
  - `toggle`: a click or Space toggles. The checkbox-list feel.
  - `replace`: a click replaces the selection. Ctrl/Cmd-click toggles and Shift extends: the file-manager feel.
  - `select(key, event)` (`:459-481`): single mode toggles off if the key is already selected and empty selection is allowed, otherwise it replaces. In multiple mode it toggles if the behavior is `toggle` **or the pointer is touch or virtual (VoiceOver)**, otherwise it replaces. The comment explains why: touch and screen-reader users have no modifier keys.
- **`extendSelection(to)`** (`:221-256`): removes the previous anchor→current range and adds anchor→to, skipping keys that cannot be selected. Items selected outside that range are kept (non-contiguous selections survive a Shift-extend). Starting from `'all'`, it selects just the one key.
- **`'all'`**: the selection may be the symbol `'all'` rather than a set (`:126-160`). `isSelected` is then `canSelectItem(key)`. This makes select-all O(1) on a million-row virtual list. `getSelectAllKeys` includes items that are currently filtered out (`:400-407`).
- **`disallowEmptySelection`**, **`disabledKeys`**, and **`disabledBehavior`**:
  - `all`: disabled items cannot be selected, focused or acted on. `ListKeyboardDelegate.isDisabled`, `:91-97`, skips them.
  - `selection`: disabled items cannot be *selected* but can still be focused and acted on. A per-item `disabledBehavior` prop can override this.
- **`focusedKey`** with `childFocusStrategy` (`first`/`last`), and `isFocused`.
- **`onAction` is separate from selection.** In `replace` behavior, Enter or a double-click is an action; Space or a click selects. RAC makes `onAction` and `selectionMode` composable on one list.

### 2.5 Keyboard delegate and typeahead

The `KeyboardDelegate` interface has these methods: `getKeyBelow/Above/RightOf/LeftOf`, `getKeyPageBelow/Above`, `getFirstKey/LastKey(key, global)` and `getKeyForSearch(search, fromKey)`.

`ListKeyboardDelegate` (`selection/ListKeyboardDelegate.ts`):

- Supports `orientation` (vertical or horizontal), `direction` (ltr or rtl), `layout` (`stack` or `grid`) and `disabledBehavior`.
- Uses a `layoutDelegate` that supplies item rects. By default this is `DOMLayoutDelegate`, which reads the DOM; with a Virtualizer it uses the `Layout`.
- Page up and down walk by rect until a page height is covered (`:329-364`).
- `getKeyForSearch` (`:367`) walks the collection in display order from `fromKey`, comparing `textValue` with an `Intl.Collator` prefix compare.

`useTypeSelect`:

- Keeps a buffer that resets after `TYPEAHEAD_DEBOUNCE_WAIT_MS = 1000` (`:21`).
- Searches from the key that was focused when the search started, then wraps to the top (`:73-81`).
- Typing the same character repeatedly cycles through items that start with it (`:115`).
- A Space in the middle of a search is part of the search, not a selection (`:61-71`).

`useSelectableCollection` (`:157-163`) has these defaults:

- `selectOnFocus = selectionBehavior === 'replace'`: in replace mode the selection follows focus.
- `escapeKeyBehavior = 'clearSelection'`.
- `shouldFocusWrap = false`.
- Ctrl/Cmd+A selects all (`:357`).
- Home and End with Ctrl/Cmd+Shift extend (`:258-264`, `:319-325`).

### 2.6 Focus strategy: roving vs virtual

- **Roving (default):** DOM focus moves to the item, and items get `tabIndex=-1` except the focused one. ListBox, GridList, Table, Tree, Menu and Tabs use this.
- **Virtual** (`shouldUseVirtualFocus`): DOM focus stays in an input, and the collection sets `aria-activedescendant`. ComboBox, Autocomplete, Menu-in-Autocomplete, and GridList/Table/TagGroup can opt in.
- `Autocomplete.tsx` connects *any* collection to a text field through two contexts: `FieldInputContext` for the input and `SelectableCollectionContext` for the `filter` function and virtual focus (`Autocomplete.tsx:44-114`). The collection filters itself with `collection.filter(fn)`.

### 2.7 Virtualizer and Layout

- `Virtualizer` (stately) holds the collection, the layout, a visible rect, and `ReusableView`s that are recycled.
- `Layout` is an abstract class (`virtualizer/Layout.ts:31`) with `getVisibleLayoutInfos(rect)`, `getLayoutInfo(key)`, `updateItemSize(key, size)`, `getContentSize`, `getDropTargetFromPoint`, and so on. It also *is* the `LayoutDelegate` that keyboard navigation uses for rects (paging).
- `ListLayout` supports a fixed `rowHeight` or an `estimatedRowHeight`, and caches layout nodes. But `buildCollection` (`ListLayout.ts:378-420`) iterates **every** collection node on each update. It skips building nodes above the valid rect but still walks them. Issue #10706 "Virtualized Table: scroll frame cost grows with the number of rows scrolled past" and #11079 "[Table] Opt-in lazy rows: create row nodes from item data…" are the symptoms.

### 2.8 Async loading, DnD, filtering

- **Async:** `useAsyncList` (`react-stately/src/data/useAsyncList.ts`) does `load`/`loadMore` with an opaque `cursor`, an `AbortSignal`, `sort` and `filterText`. RAC has `ListBoxLoadMoreItem` (`ListBox.tsx:719-760`), a `LoaderNode` in the collection with `isLoading`/`onLoadMore` that fires through `useLoadMoreSentinel` (an IntersectionObserver). The Layout places loaders at their estimated position even when they are out of view.
- **Drag and drop:** `useDraggableCollection`, `useDroppableCollection` and `DragAndDrop.tsx`/`useDragAndDrop.tsx`.
  - Drop targets are `{type:'root'}` or `{type:'item', key, dropPosition:'before'|'on'|'after'}`.
  - A `DropTargetDelegate` maps a point to a target. `ListDropTargetDelegate` uses layout rects, and `TreeDropTargetDelegate.ts` exists for trees.
  - Drop indicators are rendered as extra collection children (`Collection.tsx` `renderAfterDropIndicators`).
  - Keyboard DnD is fully supported.
- **Filtering:** `useFilter` (collator-based `startsWith`/`contains`/`endsWith`), `collection.filter(fn)` (which rebuilds), and `Autocomplete`.

### 2.9 Composition and styling: contexts, slots, render props

- **`Provider`** (`utils.tsx:151`) nests many contexts.
- **`useContextProps(props, ref, Context)`** (`utils.tsx:329`) merges the props a parent puts in context with the component's own. It is slot-aware: `slots: {increment:{…}, decrement:{…}}` plus `slot="increment"`. An invalid slot throws an error listing the valid ones (`utils.tsx:306-323`). This is how a `Button` inside a `Select` becomes the trigger with no wiring.
- **Render props** (`useRenderProps`, `utils.tsx:235`): `className`, `style` and `children` may each be functions of state (`{isSelected, isFocused, isFocusVisible, isDisabled, isPressed, isHovered, selectionMode, selectionBehavior, …}`). The same state is reflected as `data-selected`, `data-focused`, and so on (`ListBox.tsx:629-633`), for CSS.
- **`renderEmptyState`** on ListBox, GridList, Table and Tree (`ListBox.tsx:180, 385-391`).

**The craft_ui equivalents already exist:**

| RAC | craft_ui |
|---|---|
| `data-*` attributes and render-prop className | `State` on elements plus `Look::when(State::Selected, …)` (`recipe`) |
| Slot styling | `style_part(Part, …)` |
| `useContextProps` | Environment values (`rx/env.rs`, `rx/context.rs`) |

We do not need slots for wiring if components are builders. Slots solve a JSX problem: positional children that need roles.

---

## 3. Which RAC components share the core

The files that use `createLeafComponent`/`createBranchComponent`/`CollectionBuilder` are: ListBox, GridList, Menu, Select, ComboBox, Table, Tree, TagGroup, Tabs, Breadcrumbs, Header, Separator, Collection, plus the newer ProgressList and Wizard.

- Select and ComboBox *contain* a ListBox inside a Popover. Their collection is built by a hidden render of the ListBox children, so the trigger can show the selected item's text.
- Menu shares the selection and keyboard core but uses `useMenu` roles (`menu`/`menuitem`/`menuitemradio`/`menuitemcheckbox`).
- Table uses a grid keyboard delegate and `TableLayout`. Tree uses `useTreeState` (an expanded-keys set) that flattens on expand.
- Tabs and Breadcrumbs use the collection only for keys and ordering, not for selection richness.

So the "collection core" in RA is: the node collection, `SelectionManager`, `useSelectableCollection`/`useSelectableItem` with a keyboard delegate, and optionally the Virtualizer. **Every** selectable component goes through it.

---

## 4. Known pain points and critiques

Issue titles are from adobe/react-spectrum, via REST search. Bodies were not readable.

- **Render cost of collections and items:**
  - #8722 "react-aria-components Select performance issues" (open)
  - #8617 "Slow table performance" (open)
  - #10088 "[Table] Cell render triggers the render of the whole table" (open)
  - #10759 "TableStateContext changes identity every render, so ResizableTableContainer re-renders every cell" (open)
  - #10775 "useSelectableItem always runs useLongPress (~26% of a Table Cell render)" (open)
  - #5707 "Controlled Tables are sluggish due to excessive rendering"
  - #8094 "RAC - Table performance very slow when rendering new collections"
  - #7814 "controlled combobox with virtualizer takes very long to open/close popover"

  Root causes: per-item hooks and context that rerender on any state change, the double render, and clones.
- **Virtualizer scaling:** #10706 (above: frame cost grows with rows scrolled past) and #11079 (open request to create row nodes lazily from item data). Both trace back to the collection being a fully materialized linked list.
- **Fake-DOM edge cases:** #5734, #8740, #10500 "`CollectionRendererContext` leaks into overlay content, crashing nested collections", #10755 "Collection components and keyboard handling break with preact/compat".
- **Static vs dynamic and `dependencies` footguns:** #6981. This is also a long-standing FAQ.
- **Bundle and module structure:** #10770 "Runtime import cycles between internal modules break Module Federation", #9213 (locale plugin). Bundle size is a frequent community complaint about react-aria in general. No single issue was found that confirms a number, so treat this as anecdotal.
- **a11y × perf:** #11136 "Use of `inert` causes O(n²) freeze when text is selected and VoiceOver is on", and #7377 "`ariaHideOutside` on pages with many DOM elements has very slow performance".

**The lesson:** RA's *behavior* is rarely the complaint. The *cost model* is: collections as rendered trees, per-item hook overhead, and O(n) walks. That cost model is exactly what families replace.

---

## 5. What craft_ui has today (cited)

### 5.1 Foundations that already exist and are better than RA's

| Need | craft_ui / craft_planes | Where |
|---|---|---|
| Keyed data | `cx.keyed::<K,V>()`: a cell per key | `ui/src/rx/lists.rs:515` (`Ui::keyed`) |
| Filtered or ordered view, per changed entry | `Selection` = ranks `Projection` + `Ranked<(S,K)>` order + splice `Log` | `lists.rs:71-80`, `ranked` at `lists.rs:605` |
| Groups/sections | `Groups`: `BTreeMap<G, Ranked<(R,K)>>` + per-group splice log; `Group` implements `Order` | `lists.rs:266-306`, `group_by` at `lists.rs:587` |
| Position of a key / key at a position | `Order::place` (O(log n)), `keys_at`, `next` | trait at `lists.rs:380-412`, impls at `lists.rs:414-476` |
| Changes by place | `Splice::{Out(i), In(i,k)}` + `Log::since(count)` | `lists.rs:207-260` |
| Order-statistic set | `Ranked<T>`: blocks + Fenwick tree, O(log n + BLOCK) | `planes/src/ranked.rs:1-130` |
| Row heights, prefix sums | `Measured<K>`: treap of measured and estimated pieces, `top_at`/`meeting`/`splice` O(log pieces) | `planes/src/measured.rs:1-60, 212-272` |
| Virtualized rows over an `Order` | `KeyedVirtualList`, replays splices, `scroll_to`, `focus(key)` mounts the row, `at_end` | `ui/src/rx/virtual_list.rs:1-50, 749-860` (`focus` at :846, `at_end` at :823) |
| Template rows (one compute per site) | `for_each_in(..).template(..)`, `.virtualized(h).template(..)`, row rekeying | `rx/for_each.rs:140, 227`; `rx/template.rs`; `planes/src/rows.rs`, `bindings.rs` |
| "Is this row selected?" in O(1) rows per change | `cx.which(source)` + `Which::is(cx,&k)` (indexed edge: old and new key only) | `ui/src/rx/mod.rs:318`; `planes/src/lib.rs:2953-3010` |
| Active descendant | `.aria_active_descendant(f)` + `a11y::relate` resolves the claim to the focused composite | `rx/element.rs:799`; `a11y.rs:420-461` |
| Set position | Counted from siblings, or declared via `.aria_set_position` | `a11y.rs:426-440`; `rx/element.rs:788` |
| Roles | Listbox, Option, Group, Menu, MenuItem, Tree, TreeItem, Table, Row, Cell, TabList, Tab, Combobox… | `a11y.rs` `enum Role`; `owns_active_descendant` at ~:164 |

### 5.2 What the kit components do instead: duplication and gaps

**Six implementations of "next enabled, wrapping".**

| Component | Location | Disabled skip | Wrap | Sections | Notes |
|---|---|---|---|---|---|
| Select | `forms.rs:868-873` | yes | yes | no | requires mounted `refs[i]` |
| Combobox | `combobox.rs:193-200` | yes | yes | no | allocates a filtered Vec on each press |
| Menus | `menus.rs:224-229` | yes | yes | no | |
| TabBar | `layout.rs:142-155` | yes | yes | no | |
| RadioGroup | `forms.rs:390-401` | yes | yes | no | |
| List | `list.rs:33-44` (`step`) | yes | yes | yes | builds a flat `Vec<IndexPath>` each press, O(n) |
| Tree | `tree.rs:166-180` | yes | yes | no | |
| Table | `table.rs:364-372` | **no** (no disabled rows) | **no** (clamps) | no | |

Each is O(n) per keypress, and their behavior is inconsistent: Table clamps while the others wrap. RA's default is *no* wrap (`shouldFocusWrap = false`) for listboxes. Menus wrap per the APG.

**Typeahead exists only in Select.** It lives in `forms.rs:951-966` (`typed_letter`, `next_starting_with`) and is used at `forms.rs:816-822` and `:889-893`. It handles a single letter only: there is no multi-character buffer and no timeout, unlike RA (`useTypeSelect.ts:21,115`). List, Menu, Tree, Table and TabBar have none. The APG expects it for listbox, menu and tree.

**Range selection.** `extend_to` (`list.rs:52-58`) is shared by List (`list.rs:239`) and Table (`table.rs:237`). It is O(n) (`position` twice) and *replaces* the whole checked set with the run. RA keeps selections outside the old anchor range (`SelectionManager.ts:236-253`). Neither component has Ctrl+A, Escape-clears, or the replace-vs-toggle behaviors.

**Five shapes for "the selection".**

| Component | Shape |
|---|---|
| Select | `Choice` trait over `Option<T>`/`Vec<T>` (`forms.rs:612-649`); `Vec::contains` is O(n) per row |
| List | `Option<T>` + `checked_items: Vec<T>` (`list.rs:103,111`) |
| Table | `Option<K>` + `checked: Vec<K>` (`table.rs:178,187`) |
| Tree | `Option<K>` |
| Combobox | `Option<T>` |

**Three focus models, one of them broken for assistive technology.**

- **Real focus moves to each option:** Select (`forms.rs:891, 903`) and Menus (`menus.rs:230, 252`).
- **Active descendant:** Combobox (`combobox.rs:292-293`).
- **Composite focused, highlight shown only as `State::Selected`, with neither focus move nor active-descendant claim:**
  - List: `list.rs:285` for the listbox, and options at `:298-299`.
  - Table: `table.rs:363` and `:325-326`.
  - Tree: `tree.rs:165` and `:207-208`.

  `relate` only sets `active_descendant` for nodes that claim it (`a11y.rs:454-460`), so in these three components a screen reader hears nothing when the arrow keys move the highlight. This is the most important correctness finding.

**Per-row selected state is O(n) per change.** The rule `cx[selected] == Some(item)` (or `cx[active] == Some(at)`) runs in **every** row on every arrow press:

- `list.rs:299, 315`
- `table.rs:324`
- `tree.rs:206` (via `is_selected`)
- `combobox.rs:292-293`
- `forms.rs:913` (`cx[chosen].has(..)`)

`cx.which` exists for exactly this case (`rx/mod.rs:315-318`, FRICTION.md item 10) and no component uses it.

**Items are snapshots or indices, not keys.**

- Select copies `items` into `all` when the list opens and keys rows by index (`forms.rs:851-860, 910`). Items that change while the list is open are not followed.
- Combobox keys by index into a `Vec<T>` (`combobox.rs:180-186, 287`).
- Command flattens groups to indices (`command.rs:102-113`).
- Tree re-flattens the whole tree on each change (`tree.rs:73-85, 154`) and finds positions linearly (`tree.rs:168-170`).
- Table is *given* a `Shown` (possibly a `Selection` with an O(log n) `Order`) but keeps only `rows.keys(cx)` (`table.rs:172`). It then sorts a `Vec` in a derive (`table.rs:221-232`) and virtualizes over plain keys (`table.rs:321`). It loses splice-based updates and O(log n) place, and `keys.iter().position` runs on each keypress (`table.rs:366-368`).

**Filtering is reimplemented four times.**

| Component | Location | Match | Sections |
|---|---|---|---|
| Select | `forms.rs:856-859` | lowercase `contains` | |
| Combobox | `combobox.rs:180-186` | custom `filter(query, item, name)` | |
| List | `list.rs:79-87` (`search`) | label or keywords | title-match keeps the section |
| Command | via List | | |

None uses `cx.filter`, so none is incremental. `Groups` (`lists.rs:266`) is used by no component for sections. List uses `ListSection` Vecs (`list.rs:62`).

**Disabled has four signatures.** `Fn(&T)` (Select `forms.rs:717`, Combobox), `Fn(&Ctx,&T)` (List `list.rs:156`), a field (Tree `TreeItem::disabled`), and `bool` per entry (Menu). There is no `disabledBehavior`.

**Virtualization covers one component.** Only Table virtualizes. Select, Combobox, List and Command mount every option.

**Set position is wrong for sections and virtualized lists.** `relate` counts set position among siblings with the same parent and role (`a11y.rs:426-440`):

- With List's section wrapper columns (`list.rs:291`), positions restart per section. That is acceptable only if the wrapper is a `Role::Group`, and today it is a plain column with no role.
- In a virtualized list, only mounted rows count, so "3 of 12" is wrong.

Nothing calls `aria_set_position` (`rx/element.rs:788`). Template sites hold semantics statically (`template.rs` `Site.semantics`), so a per-row declared position needs a bound property: a new `Bind` variant.

**Missing entirely:** async load-more (although `ListHandle::at_end` exists, `virtual_list.rs:823`), collection DnD, select-all as `'all'`, `onAction` vs selection, and a page-up/down delegate.

---

## 6. React Aria piece by piece, mapped onto craft_ui

The columns are: (a) what craft_ui already has, (b) what is missing, (c) the foundation to use.

| RA piece | (a) have | (b) missing | (c) foundation |
|---|---|---|---|
| Collection (nodes, keys, sections) | `Keyed`, `Selection`, `Groups`, `Order` | one flattened order with **header, separator, empty and loader slots** and item `text` | **Families.** `Outline` = `Ranked<(SectionRank, SlotRank, Slot<K>)>` driven by `Groups`' splice log. No fake render. |
| `items` + render fn / static children | `for_each_in(..).row`/`.template` | — | **Template rows** (strictly better: one compute per site, rows rekeyed on filter or scroll) |
| `textValue` | `label`/`ItemText` closures per component | one projection | `cx.map(source, text)` → `Projection<K, Text>` (shared by typeahead, filter and a11y name) |
| `filter()` (rebuild) | `cx.filter` (incremental per entry) | query-narrowing shortcut | **Families**, see §7.6 for the honest cost |
| SelectionManager | `Choice` (`forms.rs:612`), `extend_to` | modes, behaviors, `'all'`, `disabledBehavior`, anchor+current, onAction split | **Port RA semantics as-is** into a `no_std` `SelectionLogic`; store it in cells. Per-row reads via a new **membership family** (generalized `which`). |
| KeyboardDelegate / ListKeyboardDelegate | 6 ad hoc `next` fns | trait + list/grid/tree impls, paging, rtl/horizontal | **Port the interface.** Implement it over `Outline` (O(log n) via `Ranked`) and `Measured` for page up/down. |
| `DOMLayoutDelegate` (rects) | `Measured::top_at/meeting` | — | **Families** (no DOM reads) |
| useTypeSelect | single-letter `next_starting_with` | buffer, 1 s reset, same-char cycle, Space-in-search, collator | **Port as-is.** A walk in display order is fine (human speed). Use `crate::intl` for folding. |
| Focus: roving vs virtual | real focus (Select/Menu), activedescendant (Combobox) | one switch; fix List/Table/Tree | `Focus::{Roving, Virtual}`; roving via `ListHandle::focus` (`virtual_list.rs:846`); virtual via `aria_active_descendant` + `which` |
| Virtualizer + ListLayout | `KeyedVirtualList` + `Measured` + splices | sections/headers in the window; loader slot | **Families** (strictly better: O(log pieces) vs RA's O(n) `buildCollection`) |
| useAsyncList / LoadMoreItem | tasks (`planes/src/tasks.rs`), `at_end` | `Loader` slot + `on_load_more` when the window meets it; cursor and abort | Families for state; port the cursor API shape |
| DnD (draggable/droppable collection) | `Element::on_drag` | `DropTarget{key, Before/On/After}` from `Measured` | Families for geometry; **port** RA's target model and keyboard DnD later |
| Autocomplete (any collection + field) | Combobox/Select/List each wire their own | a context connecting a `TextInput` to any `Collection` | Port the idea: `Collection::search(query)` + `Focus::Virtual` |
| Render props / `data-*` | `State` + `Look::when` | per-row `is_focused`/`is_selected` as cheap reads | `which` + membership family |
| Slots / `useContextProps` | env/context | not needed for builders | **Do not port** |
| `dependencies`, WeakMap cache | — | — | **Do not port** (rules track their reads) |

---

## 7. Proposed design: `rx::collection`

### 7.1 Shape

```
         data (families)                      state (cells + families)           behavior (pure fns + handlers)
 Keyed<K,V> ─┬─ cx.filter / cx.select ─┐
             ├─ text:  Projection<K,Text>      Choice<K>                           Delegate (trait)
             ├─ off:   Projection<K,()>  ──►   ├ selected: Input<Picked<K>>  ──►   ├ ListDelegate(Outline)
             └─ group: Projection<K,(G,R)>     ├ member:   Members<K> (family)     ├ GridDelegate(Outline, cols)
                         │                     ├ anchor/current: Input<Option<K>>  └ TreeDelegate(Outline, levels)
                         ▼                     ├ focused: Input<Option<K>> + Which  Typeahead (buffer, deadline)
             Outline<K>: Ranked slots          └ mode/behavior/disabled_behavior    Focus::{Roving, Virtual}
             + splice Log + Measured heights                                         on_key / on_press → SelectionLogic
```

### 7.2 What each family holds

| Name | Holds | Kept by | Cost of a change |
|---|---|---|---|
| `source` | `Keyed<K,V>` (or any `Query`) | app | — |
| `kept` | `Selection<K,V,R>` = source ∩ search query ∩ app filter | `cx.filter`/`cx.select` | O(changed · log n); query edit O(n) picks (§7.6) |
| `text` | `Projection<K, Text>` | `cx.map(kept, text)` | per changed entry |
| `off` | `Projection<K, ()>` of disabled keys | `cx.map`/`filter_map` | per changed entry |
| `sections` | `Groups<K,V,G,R>` over `kept` | `cx.group_by` | per changed entry |
| `enabled` | `Selection` = `kept` minus `off`, in the same order | `cx.filter` | per changed entry |
| `outline` | `Ranked<(Gr, Kind, R, K)>` where `Kind` orders Header < Item < Separator. Headers are present while their group is non-empty (or matches the query). It also holds the trailing `Empty`/`Loader` slots. Its own `Log<Splice<Slot<K>>>` is fed from `Groups`' log (`lists.rs:266-306`). | `Outline::catch_up` | O(log n) per splice |
| `heights` | `Measured<Slot<K>>` | `KeyedVirtualList` (`virtual_list.rs`) | O(log pieces) |
| `focused` | `Input<Option<K>>` + `Which<Option<K>>` | `Choice` | 2 rows rerun |
| `selected` | `Input<Picked<K>>`, where `enum Picked<K> { Keys(BTreeSet<K>), All }` | `Choice` | — |
| `member` | `Members<K>`: an indexed family `k ↦ selected.has(k)`. A write raises only the symmetric difference (old ∖ new ∪ new ∖ old), and `All` ↔ `Keys` raises the family as a whole. | **new in craft_planes**: `which` generalized from a singleton to a set (FAMILIES_UI.md §4.1 "indexed shape") | O(Δ) rows |

`Slot<K>` is `Header(G) | Item(K) | Separator(G) | Empty | Loader`. Slots are the RA node kinds, as plain data.

Why a separate `enabled` selection: "next enabled after k" becomes `enabled.next(k)` (`Order::next`, `lists.rs:421`), which is O(log n) and needs no walk over a run of disabled items. "First/last enabled" is `keys_at(0,1)` or `keys_at(len-1,len)`.

### 7.3 Selection logic (port RA's semantics verbatim)

```rust
pub enum Mode { None, Single, Multiple }
pub enum Behavior { Toggle, Replace }              // RA selectionBehavior
pub enum DisabledBehavior { All, Selection }       // RA disabledBehavior
pub enum Pointer { Mouse, Touch, Keyboard, Virtual }
pub enum Picked<K> { Keys(BTreeSet<K>), All }

/// RA's SelectionManager, minus storage: no_std, unit-testable.
pub struct SelectionLogic<K> { pub mode: Mode, pub behavior: Behavior, pub disallow_empty: bool,
                               pub anchor: Option<K>, pub current: Option<K> }
impl<K: Ord + Clone> SelectionLogic<K> {
    pub fn select(&mut self, sel: &mut Picked<K>, key: &K, by: Pointer, ord: &impl OrderOf<K>, can: impl Fn(&K) -> bool);
    pub fn toggle(..); pub fn replace(..);
    pub fn extend(&mut self, sel: &mut Picked<K>, to: &K, ord: &impl OrderOf<K>, can: impl Fn(&K)->bool); // SelectionManager.ts:221-256
    pub fn select_all(&mut self, sel: &mut Picked<K>);     // → Picked::All
    pub fn clear(&mut self, sel: &mut Picked<K>);          // respects disallow_empty
}
/// What `extend` needs of the order: place and keys by range (Outline/Selection give O(log n + run)).
pub trait OrderOf<K> { fn place(&self, k: &K) -> Option<usize>; fn keys_at(&self, a: usize, b: usize) -> Vec<K>; }
```

`Choice` (the cell-backed state) wraps this and binds to an app value. We keep the nice typed bindings from today's `Choice` trait. The value types `Option<K>`, `BTreeSet<K>`, `Vec<K>` and `Picked<K>` all implement `IntoSelection`, so `Select::new(fruit)` over an `Option<Fruit>` still works. The trait in `forms.rs:612` becomes an adapter.

### 7.4 Keyboard delegate (port RA's interface)

```rust
pub trait Delegate<K> {
    fn below(&self, cx: &Ctx, k: &K) -> Option<K>;  fn above(&self, cx: &Ctx, k: &K) -> Option<K>;
    fn left(&self, cx: &Ctx, k: &K) -> Option<K> { None }  fn right(&self, cx: &Ctx, k: &K) -> Option<K> { None }
    fn first(&self, cx: &Ctx) -> Option<K>;  fn last(&self, cx: &Ctx) -> Option<K>;
    fn page_below(&self, cx: &Ctx, k: &K) -> Option<K>; fn page_above(&self, cx: &Ctx, k: &K) -> Option<K>;
    fn for_search(&self, cx: &Ctx, search: &str, from: Option<&K>) -> Option<K>;
}
```

The implementations:

- **`ListDelegate`** handles vertical and horizontal orientation and rtl. `below` and `above` come from `enabled.next`/`prev`. With `DisabledBehavior::Selection`, use `kept` instead of `enabled`. `page_below` is `heights.first_starting_at(top_of(k) + viewport)` (`measured.rs:241-272`), mapped back through the outline, skipping headers. `for_search` walks `text` in outline order from `from`, wraps, and folds with `crate::intl`.
- **`GridDelegate`** (Table, a GridList with cells) works over rows × columns.
- **`TreeDelegate`** has `left` = collapse, or go to the parent. `right` = expand, or go to the first child.
- **`LinearDelegate`** covers TabBar, RadioGroup and Toolbar: a small `&[bool]` delegate, so these get the same code without a collection.

Keymap integration: `on_key(event, delegate, logic, focus)` is one function, a port of `useSelectableCollection.onKeyDown`:

- Arrows: plus Shift to extend.
- Home/End: plus Ctrl+Shift.
- PageUp/PageDown.
- Ctrl/Cmd+A: select all.
- Escape: clear (configurable).
- Space and Enter: select vs action.
- Typeahead.

`selectOnFocus = behavior == Replace` by default.

### 7.5 Focus strategy and a11y

```rust
pub enum Focus { Roving, Virtual }
```

**Roving:** the focused option is the focused element, with `tab_stop` only on the focused one. Moving focus calls `ListHandle::focus(key)`, which mounts an unmounted row (`virtual_list.rs:846`).

**Virtual:** focus stays in the field or composite. The option claims `aria_active_descendant(move |cx| focused.is(cx, &Some(key)))`, which is O(1) rows per move through `Which`. `relate` (`a11y.rs:454-460`) resolves the claim to the focused node.

**Fix for List, Table and Tree:** they are composite-focused today, so give them `Focus::Virtual` semantics (claim active descendant), or move them to `Roving`. The APG allows either. RA uses Roving for ListBox, Tree and Table.

Roles fall out of the collection `kind`:

| Kind | Container | Section | Item | Notes |
|---|---|---|---|---|
| Listbox (Select, Combobox, List, Command) | `Listbox` | `Group` named by header text | `Option` (`selected`, `disabled`) | Combobox field: `Combobox` + `expanded` |
| Menu | `Menu` | `Group` | `MenuItem` (+ checked → `menuitemcheckbox` / `menuitemradio`, which need two new roles) | Submenus: `expanded` |
| Tree | `Tree` | — | `TreeItem` + `aria_level`, `expanded` | |
| Table | `Table`/`Grid` | — | `Row` → `Cell` | `ColumnHeader` + sort |
| Tabs | `TabList` | — | `Tab` + `selected` | `TabPanel` |

**Set position.** Each option declares `aria_set_position(place + 1, len)` from the outline: items only, headers excluded. It must not be counted from mounted siblings. This needs a **bound** set-position property in template sites (a new `Bind` variant next to `Flag`/`Value`/`Text` in `template.rs`). Today, semantics are static per site.

**Empty state:** the `Empty` slot becomes a `Status` live region ("No results"), so typing that empties a filter is announced.

### 7.6 Filtering: what families buy, honestly

- **A data edit** (an item renamed, added, removed, or disabled) changes O(changed · log n) in `kept`/`sections`/`outline`, plus a splice to the virtual list. RA rebuilds the filtered collection: O(n) plus a clone.
- **A query edit** changes the cell every pick reads, so every entry's pick reruns. That is O(n) predicate calls, and `Tally` rebuilds whole past the `WHOLE` threshold (`lists.rs:98, 124-129`). This is the same asymptotic cost as RA. Two things are still better:
  1. Template rows are **rekeyed**, not rebuilt (`virtual_list.rs` module doc, "row reused for a key that comes in").
  2. The virtual list rebuilds only from measured rows (`Measured::rebuild`, O(m log n)).

**Improvement worth doing:** *monotone narrowing.* When the new query extends the old one and the matcher is monotone (`contains`/`starts_with`), only currently kept keys can still match. `Selection` can take a `narrows(old, new) -> bool` hint and repick over `kept` only. That makes typing cost O(|kept|), not O(n). It is a small addition to `Ui::filter` (`lists.rs:520`).

### 7.7 Async loading

`Collection::load_more(f)` adds a `Loader` slot after the last section while `loading` is true or more data is available. The virtual list's window (`ListHandle::visible`, `virtual_list.rs:805`) meeting the loader's place triggers `f` once per cursor. `f` starts a task (`planes/src/tasks.rs`) that writes into the `Keyed` source; entries arrive as splices. Provide `AsyncSource<K,V,C>` with RA's `load`/`load_more`/`cursor`/`abort`/`sort`/`filter_text` shape.

### 7.8 App API sketch: grouped, custom-rendered, filterable, virtualized Select

```rust
let people  = cx.keyed::<PersonId, Person>();
let chosen  = cx.input(None::<PersonId>);
let query   = cx.input(String::new());

Select::over(chosen, people)                           // value: Option<K> | BTreeSet<K> | Picked<K>
    .text(|_, p| p.name.clone())                       // typeahead, filter, a11y name (RA textValue)
    .sections(|_, p| p.team, |cx, team| cx[teams][team].name.clone())  // Groups + header text
    .disabled(|_, p| !p.active)                        // DisabledBehavior::All by default
    .search(query)                                     // a field over the list; Focus::Virtual
    .matching(|q, _p, text| intl::fold(text).contains(&intl::fold(q)))  // monotone → narrows
    .virtualized(32.0)
    .option(|t| row().gap_2()                          // template row: one compute per site
        .child(avatar(move |cx| cx[t.item].avatar.clone()))
        .child(text(move |cx| cx[t.item].name.clone()))
        .when(State::Selected, |s| s.font_semibold())) // RAC data-selected equivalent
    .empty(|_| label(Msg::NoPeople))
    .load_more(move |cx| fetch_people(cx, people))     // Loader slot + window trigger
```

Static data stays as short as today, and compound-style sugar lowers to the same data:

```rust
Select::new(fruit).items([Fruit::Apple, Fruit::Pear]);                    // keys = values
Select::new(fruit)
    .section(Msg::Citrus, [Fruit::Lemon, Fruit::Lime])                    // ≈ shadcn SelectGroup
    .separator()
    .section(Msg::Other,  [Fruit::Apple]);
```

The same core, used directly by a custom widget:

```rust
let c   = cx.collection(people).text(..).sections(..).disabled(..).search(query, matcher).build();  // &'b Collection<K,V,G>
let sel = cx.choice(c, chosen).mode(Mode::Multiple).behavior(Behavior::Replace);
listbox(c, sel).focus(Focus::Roving).virtualized(28.0).option(|t| ..).on_action(|cx, k| open(cx, k))
```

`Listbox`, `Select` (trigger + popover + `Listbox`), `Combobox` (field + popover + `Listbox`, Focus::Virtual), `Command` (dialog + field + `Listbox`, `on_action`), `Menu` (`Listbox` with menu roles, action-only, `Behavior::Toggle` for check items), `Tree` (`TreeOutline` built from an expanded-keys set, `TreeDelegate`), `Table` (`GridDelegate`, column sort → `cx.sort_by` instead of a Vec sort), and `TabBar`/`RadioGroup`/`Toolbar` (`LinearDelegate`) all become thin shells.

### 7.9 Copy as-is vs where families are strictly better

**Copy as-is (it is right):**

- `select()` including touch/virtual-pointer → toggle (`SelectionManager.ts:459-481`).
- `extendSelection` keeping non-contiguous items (`:221-256`).
- `'all'` selection.
- `disallowEmptySelection`.
- `disabledBehavior` all vs selection.
- `selectOnFocus = behavior == replace`; Escape clears; Ctrl+A.
- The `KeyboardDelegate` method set and its page semantics.
- Typeahead (1 s buffer, search from the start key then wrap, same-char cycling, Space continues the search).
- Roving by default, virtual focus for text-field-driven collections.
- Node kinds (item/section/header/separator/loader); sections dropped when only their header remains after a filter; trailing separators trimmed.
- `onAction` separate from selection.
- `renderEmptyState`.
- The DnD target model `{key, before|on|after} | root`.
- The async list shape (`cursor`, abort).

**Families do strictly better:**

- **No second render to build the collection.** It is `Keyed` + projections, versus `Document.ts`/`CollectionBuilder`.
- **O(log n) positions** (`Ranked`, `Order::place`), versus `at()` unimplemented and linked-list walks. This affects range selection, set position and scroll-to-key.
- **Per-changed-entry maintenance of filter, sort and groups, with splice logs**, versus whole rebuilds on each filter.
- **A virtualizer fed by splices with a prefix-sum tree** (O(log pieces)), versus `ListLayout.buildCollection` walking every node (issue #10706).
- **Selection and focus changes rerun two rows** (`which`, plus the proposed `Members` for sets), versus context-driven item rerenders (#8722, #10088, #5707).
- **Template rows:** one compute per site, rows rekeyed on scroll or filter, versus a render function per item plus a WeakMap cache plus `dependencies`.
- **No `dependencies` footgun:** rules track their reads.

---

## 8. Phased implementation plan

### Phase 0: quick wins, no new abstractions (1–2 days)

1. Use `cx.which` for per-row highlight and selection in List (`list.rs:299, 315`), Table (`table.rs:324`), Tree (`tree.rs:206`), Combobox (`combobox.rs:292-293`) and Select (`forms.rs:913`, single choice).
   - *Test:* a counting rule per row; moving the highlight in a 1,000-row List runs ≤ 2 row rules. Mirror `reactive/planes/tests/members.rs::members_agree_with_a_rule_per_row_and_run_only_changed_rows`.
2. Make List, Table and Tree announce the highlight: either claim `aria_active_descendant` on the highlighted row, or move to roving focus.
   - *Test:* an a11y snapshot after Down: the composite's `active_descendant == Some(row.id)` (`A11yNode.active_descendant`, `a11y.rs`).
3. Give List section wrappers `Role::Group` named by their title (`list.rs:291`).
   - *Test:* the a11y tree has group → option, and `pos_in_set` restarts per group.
4. Make Table keep the `Order` it is given (`table.rs:172`): virtualize over `Source::Order` and use `cx.sort_by` for column sort.
   - *Test:* editing one entry of a 100k-row sorted table produces one splice, and no full rebuild of `Measured`.

### Phase 1: `Outline` + `SelectionLogic` (pure, heavily tested)

- `collection/outline.rs`: `Slot<K>` and `Outline` built over `Groups` (or `Selection` for no sections) with header, separator, empty and loader slots, a splice log, `place`/`keys_at`/`next`/`prev`, and items-only positions.
- `collection/selection.rs`: `SelectionLogic`, `Picked`, and `OrderOf`.
- **Tests:**
  - **Model test** (100k random ops, like `planes/tests/model.rs`): after random inserts, removes, regroupings and disables, `Outline` equals a naive flatten (`BTreeMap` → Vec). Replaying the splice log from any recorded count reproduces the order.
  - Headers appear and disappear with their group's first and last item; a section with only a header after a filter is dropped (RA `SectionNode.filter`).
  - **Port RA's SelectionManager behaviors as table tests:** single replace/toggle-off; multiple+replace click replaces; Ctrl-click toggles; a touch click toggles; Shift-extend keeps outside items and shrinks when moving back toward the anchor; extend from `All` selects one; `disallow_empty` blocks clearing the last item; disabled keys are never added by extend or select-all; `All.has(k) == can_select(k)`.
- **Property:** `extend(a→b)` then `extend(a→c)` equals `extend(a→c)` from the same base.

### Phase 2: `Members` family in craft_planes

- `cx.members(set_rule) -> Members<K>`, with `is(cx, &k)`. A write raises only `old △ new`, and an `All` toggle raises the whole family. This is a sibling of `which` (`planes/src/lib.rs:2953-3010`).
- **Tests:** a model test against a naive per-row rule; callgrind on `examples/profile.rs` stays within noise (the FAMILIES.md constraint); select-all over 1M keys is O(1) writes.

### Phase 3: `Delegate` + typeahead + `on_key` + `Listbox`

- `ListDelegate` (with orientation, rtl, and disabled behavior), `LinearDelegate`, paging via `Measured`, and `Typeahead { buffer, deadline }` driven by the frame clock.
- `Listbox` component (roving and virtual), with template options, `.empty`, `.on_action`, and virtualization.
- Migrate **List** and **Command** onto it. Delete `step`, `search` and `extend_to` from `list.rs`.
- **Tests:**
  - Keep GPUI's `prev_next_*` tests (`list.rs:369-408`) against `ListDelegate`.
  - Typeahead: "b","b" cycles through the B items; "bl" within 1 s jumps to "Blueberry"; after 1 s "l" restarts; Space mid-search does not select.
  - PageDown with mixed measured and estimated heights lands on the first row starting past one viewport.
  - Ctrl+A → `All`; Escape → clear (configurable).
  - Virtual focus: DOM focus stays in the field and `active_descendant` follows.
  - Roving focus onto an unmounted row mounts it and focuses it (`ListHandle::focus`).
  - Disabled behavior `Selection`: arrows land on a disabled row, and Space does not select it.

### Phase 4: Select, Combobox, Menu, Tabs/Radio/Toolbar

- **Select:** trigger + popover + Listbox. Keep the `Choice` typed bindings as an adapter. Closed-trigger typeahead uses the same `Typeahead`.
- **Combobox:** field + Listbox in `Focus::Virtual`; `Unmatched` stays.
- **Menu:** Listbox with menu roles, action-only, and check items via `Behavior::Toggle`. Add `MenuItemCheckbox`/`MenuItemRadio` roles.
- **TabBar, RadioGroup, Toolbar:** `LinearDelegate`. Delete `forms.rs:868-873, 951-966`, `combobox.rs:193-200`, `menus.rs:224-229`, `layout.rs:142-155` and `forms.rs:390-401`.
- **Tests:** parity of the existing component tests, plus an a11y snapshot per component (roles, selected, expanded, set position on a virtualized 10k-option Select with the Nth option focused: `pos_in_set == N`, `size_of_set == 10k`).

### Phase 5: Tree and Table on the core

- **`TreeOutline`:** expanded keys + parent projection → `Outline` with `level`. Expanding splices in the subtree; there is no full re-flatten (`tree.rs:73-85`). Use `TreeDelegate`. Consider `planes/src/fold_tree.rs` for subtree counts.
- **Table:** `GridDelegate`; row selection via `Choice`; checkboxes = `Multiple + Toggle`; Shift-extend gets RA semantics.
- **Tests:**
  - Expanding a folder with 10k descendants in a 100k-node tree touches O(subtree) for the splice plus O(log n) positions.
  - Left/Right match the APG.
  - The Table header "select all" uses `All`, with the indeterminate state computed from the `Members` count.

### Phase 6: async and DnD

- `AsyncSource` with cursor and abort, the `Loader` slot, and `on_load_more` from the window.
- **DnD:** a `DropTarget` from `Measured` (`top_at`, `meeting`), reorder writes, keyboard DnD (port RA's state machine), and drop indicators as outline slots.
- **Tests:**
  - Scrolling to the end triggers exactly one load per cursor.
  - An aborted load writes nothing.
  - A drop position computed for a y at a boundary between estimated and measured rows.
  - Keyboard DnD announces source and target.

### Phase 7 (optional): monotone narrowing in `Ui::filter`

- A `narrows` hint, so typing an extending query repicks only over `kept`.
- **Tests:** a model test (narrowed result == full refilter); callgrind for typing 5 characters over 100k items.
- **As built:** `Ui::filter_narrowing(source, query, narrows, keep)` in `rx/lists.rs`. An entry left out
  reads a "widened" counter instead of the query, so it is tested again only when the query stops narrowing.
  An entry kept reads the query. No craft_planes change was needed (`cx.untracked`).
  `tests/narrowing.rs`:
  - The model test: 400 random steps, always equal to `cx.filter`.
  - Typing 5 characters over 100k entries tests 231,539 entries instead of 500,000; from the third keystroke
    on, it tests only the kept ones.
  - The limit: a projection change that a quarter or more of the entries read reruns the whole projection
    (`project.rs` `cell_changed`), so the saving starts once a query keeps under a quarter.
  The gallery's Table story searches plans with it (case `rows_narrow_as_a_search_is_typed`).

---

## 9. Risks and open questions

- **Template-site semantics are static.** Per-row `aria_set_position` and `aria_level` need a bound property in `template.rs`/`rows.rs`. Without it, virtualized options must fall back to per-row (non-template) builds.
- **`Groups` exposes no whole-order log.** `Groups::read` keeps a log per `(G, Splice)` (`lists.rs:266-306`). The `Outline` needs group-order splices as well (a group appearing or vanishing). That is a small extension.
- **The `Members` family touches craft_planes hot paths.** It must meet the FAMILIES.md "no performance lost" constraint. `which`'s precedent (proxy, indexed edge) suggests it will.
- **Menus' APG semantics differ from listbox** (wrapping, no selection, submenus). Keep menu-specific open/close logic in `menus.rs`, and share only the collection, delegate, typeahead and focus.
- **Sources:** the docs site was not reachable from this session (react-spectrum.adobe.com would have to be allowed in the session's network settings). GitHub issue bodies were not readable, so §4 relies on issue titles only.
