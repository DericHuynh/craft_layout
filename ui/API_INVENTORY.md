# Craft UI and reactive API inventory

Run `tools/api_inventory.py` on the rustdoc JSON for `craft_ui` and
`craft_planes` to regenerate this file. The default UI features enable
`std` in `craft_planes`. Each item appears at its shortest public path
outside the prelude when available. Other paths are listed as aliases.
Inherent methods shared across implementations are listed once by name.

## `craft_planes`

struct (62) · trait (31) · function (15) · enum (8) · type_alias (1) · constant (1) · macro (1)

119 items at 119 paths. Of these, 0 have multiple paths outside the prelude.

### `craft_planes`

- **constant** `DEFAULT_ROUND_LIMIT`
- **enum** `Dynamic` — implements Brand, Persistent, Under
- **enum** `KeySet` — variants Keys, All · implements MemberSet
- **enum** `Later` — implements Value
- **enum** `Local` — implements Mode
- **enum** `Now`
- **enum** `Shared` — implements Mode
- **function** `__fresh_root` — ()
- **function** `fresh` — (f)
- **function** `fresh_shared` — (f)
- **function** `lens` — (place, get, get_mut)
- **function** `panicking` — ()
- **function** `root` — (f)
- **function** `root_shared` — (f)
- **function** `staged` — (start)
- **function** `track` — (f)
- **function** `try_staged` — (start, done)
- **function** `untrack` — (f)
- **macro** `brand`
- **struct** `Action`
- **struct** `App` — methods (4) cx, new, poll, send · implements Drop
- **struct** `Async` — methods (4) depend_on, get, with, within · implements Depend, Handle, Index, LensPlace, LensPlaceMut, Lives
- **struct** `Bag` — methods (11) all, any, collect, count, filter, filter_map, inspect, map, max, min, sum
- **struct** `CancelGuard` — methods (3) finish, new, token · implements Drop
- **struct** `Cancellation` — methods (2) is_cancelled, on_cancel
- **struct** `CellAt` — implements Handle
- **struct** `Census` — fields inputs, effects, derived
- **struct** `Chain` — methods (26) all, any, collect, count, filter, filter_map, first, fold, fold_with, group_by, inspect, last, map, max, min, nth, position_of, product, reduce, rev, skip, sort_by, sort_by_key, sum, take, unordered
- **struct** `Child` — implements Dispose, Parent
- **struct** `Cx` — methods (109) action, affects, alloc, alloc_owned, alloc_slice, at, at_root, atomic, atomic_with, call, cancel, cancel_action, catch, catch_cycle, cell_of, cells, cells_of, changed_since, depend_on, dependencies, derive, derive_in_place, dispose, effect, enter, family, fields, flush, flush_in, forget, forget_unread, forget_when_unread, get, get_mut, handler, has_handler, has_ready_tasks, input, insert, is_alive, is_fetching, is_live, is_loading, is_observed, is_pending, iter, join_action, keyed, keyed_dense, keys, keys_in_order, latest, leave_action, len, live_scope, loading, map, map_get, map_iter, members, members_of, model, new, on_change, on_cleanup, on_sent, on_wake, optimistic, poll_ready, poll_ready_budget, project, project_dense, receive, recursive_family, reload, remove, replace, reset, resource, retain, scope, scope_in, set, set_optimistic, set_round_limit, settle, settle_for, settle_in, settle_on, state, subscribe, take, task, this, touch, trace, track, tracked, transaction, try_read, unheld, untrack, untracked, update, update_keys, when_ready, which, writable, writer · implements Drop, Index, IndexMut
- **struct** `Cycle` — implements Display, Error
- **struct** `Derived` — methods (4) depend_on, get, with, within · implements Depend, Handle, Index, LensPlace, LensPlaceMut, Lives
- **struct** `Draft` — methods (8) changed, clear, get, insert, iter, reconcile, remove, set
- **struct** `Effect` — implements Dispose
- **struct** `Entry` — methods (6) collection, get, get_mut, key, new, restamped · implements Index, IndexMut, LensPlace, LensPlaceMut
- **struct** `Family` — methods (1) within · implements ByKey, Depend, Lives, MapSource
- **struct** `Field` — methods (2) raw_eq, within · implements Depend, Handle, Index, IndexMut, LensPlace, LensPlaceMut, Lives, Settable
- **struct** `Fresh` — implements Brand, Under
- **struct** `Groups` — methods (7) collect, count, fold, max, min, reduce, sum
- **struct** `Handler` — methods (2) unscoped, within
- **struct** `Input` — methods (4) depend_on, get, with, within · implements Depend, Handle, Index, IndexMut, LensPlace, LensPlaceMut, Lives, Settable
- **struct** `Joined`
- **struct** `Keyed` — methods (3) entry, incremental_iter, within · implements ByKey, Collection, Depend, Lives, MapSource
- **struct** `Lens` — methods (1) parts · implements Index, IndexMut
- **struct** `Map` — methods (2) incremental_iter, within · implements ByKey, Depend, Lives, MapOf, MapSource
- **struct** `MapChain` — methods (19) collect, count, filter, filter_map, fold, fold_with, group_by, inspect, map, max, min, product, reduce, rev, skip, sort_by, sort_by_key, sum, take
- **struct** `Members` — methods (3) count, get, is
- **struct** `Mismatch` — fields site, family, slot
- **struct** `Mut` — implements Deref, DerefMut
- **struct** `Mutation` — methods (4) cancellation, set, update, write
- **struct** `NotReady`
- **struct** `Optimistic` — methods (1) within · implements Handle, Index, LensPlace, LensPlaceMut, Lives
- **struct** `Ordered` — methods (12) collect, filter, filter_map, first, inspect, last, map, nth, position_of, rev, skip, take
- **struct** `Part` — methods (4) capacity, is_empty, len, push · implements Drop
- **struct** `Pool` — methods (14) each_distinct, each_distinct_checked, each_sorted, fill, from_rayon, machine, map, map_with, new, of, run, scope, threads, worker
- **struct** `ProjectedMap` — methods (2) incremental_iter, within · implements ByKey, Depend, Lives, MapOf, MapSource
- **struct** `Projection` — methods (2) incremental_iter, within · implements ByKey, Collection, Depend, Lives, MapSource
- **struct** `Resource` — methods (2) cell, within · implements Handle, Index, LensPlace, LensPlaceMut, Lives
- **struct** `Same` — implements Stage
- **struct** `Scope` — implements Dispose, Parent
- **struct** `SharedCx` — methods (3) new, read, write
- **struct** `Spawner` — methods (1) spawn
- **struct** `State` — methods (4) depend_on, get, with, within · implements Depend, Handle, Index, LensPlace, LensPlaceMut, Lives, Settable
- **struct** `Task`
- **struct** `Trace` — methods (3) is_empty, len, reads
- **struct** `Which` — methods (2) get, is
- **struct** `Writable` — methods (1) within · implements Depend, Handle, Index, IndexMut, Lendable, LensPlace, LensPlaceMut, Lives, Settable
- **struct** `Writer` — methods (2) send, write
- **trait** `Brand`
- **trait** `ByKey` — items (1) Key
- **trait** `Collection` — items (3) K, V, PRODUCED
- **trait** `Depend`
- **trait** `Dispose`
- **trait** `Handle`
- **trait** `Holds`
- **trait** `Lendable` — items (1) Model
- **trait** `LensPlace` — items (1) Value
- **trait** `LensPlaceMut`
- **trait** `Lives`
- **trait** `MapOf` — items (3) K, W, PRODUCED
- **trait** `MapSource` — items (3) K, V, Out
- **trait** `MemberSet` — items (3) has, listed, changes_since
- **trait** `Mode`
- **trait** `Model` — items (3) NODES, Cells, Mut
- **trait** `ModelCells` — items (2) Root, Model
- **trait** `Named`
- **trait** `Outlives`
- **trait** `Parent`
- **trait** `Persistent`
- **trait** `Settable` — items (1) Value
- **trait** `Shares`
- **trait** `Stage` — items (1) Out
- **trait** `Under`
- **trait** `Value` — items (2) Out, Cell

### `craft_planes::host`

- **enum** `RequestPhase` — variants Initial, Replacing, Deferred, Refreshing, Ready
- **enum** `Splice` — variants Out, In · methods (2) at, map
- **function** `apply_splices` — (list, ops)
- **struct** `Bindings` — methods (3) bind, unbind, within · implements Fenced
- **struct** `Measured` — methods (30) clear, estimate, first_ending_after, first_starting_at, forget, height_at, index_of, insert, insert_estimated, is_empty, key_at, len, mean, measured, measured_len, measured_rows, meeting, new, pieces, rebuild, remove, reset, set, set_estimate, set_measured, set_measured_batch, splice, top_at, top_of, total
- **struct** `PersistentSet` — methods (10) contains, difference_with, insert, is_empty, iter, len, new, ptr_eq, remove, set · implements FromIterator, MemberSet
- **struct** `Ranked` — methods (12) contains, from_sorted, insert, is_empty, iter, iter_from, len, new, nth, rank_before, rank_of, remove · implements FromIterator
- **struct** `RowTable` — methods (1) within
- **struct** `SharedCompute` — methods (1) within
- **struct** `Site` — methods (1) within · implements Fenced
- **struct** `SpliceLog` — methods (7) begin, end, extend, new, push, since, to
- **trait** `Fenced`
- **trait** `Order` — items (13) stamp, changed, next, keys, is_empty, sort, source_stamp, source_changed, in_source, len, keys_at, place, splices
- **type_alias** `Binding`

### `craft_planes::host::runs`

- **struct** `SlotRuns` — methods (17) build, count, fold, has, insert, insert_before, is_empty, members_from, next_of, parent_of, parents, remove, run_of, runs_of, shift_from, shift_of, touch

### `craft_planes::hot`

- **function** `call` — (f)

### `craft_planes::reducers`

- **function** `count` — ()
- **function** `sum` — ()
- **struct** `Count` — implements Reducer, Retract
- **struct** `Maintained` — methods (2) apply, value
- **struct** `Pair` — implements Reducer, Retract
- **struct** `Sum` — implements Reducer, Retract
- **trait** `FoldWith` — items (1) fold_with
- **trait** `Reducer` — items (5) Item, State, start, push, fanout
- **trait** `Retract` — items (2) remove, maintain

### Re-exported from other crates into `craft_planes`

- `craft_planes::Model` = `craft_macros::Model`
- `craft_planes::Stream` = `futures_core::Stream`

## `craft_ui`

struct (469) · function (388) · enum (218) · trait (99) · constant (38) · type_alias (36) · macro (7) · static (1)

1256 items at 1588 paths. Of these, 44 have multiple paths outside the prelude.

### `craft_ui`

- **enum** `Placement` — variants Top, TopStart, TopEnd, Bottom, BottomStart, BottomEnd, Left, LeftStart, Right, RightStart, Center, OutlineTopLeft, OutlineTopRight, OutlineBottomRight, OutlineBottomLeft · constants ALL · methods (2) as_exhaustive, into_exhaustive *(also `craft_ui::prelude::Placement`)*
- **function** `viewport` — () *(also `craft_ui::prelude::viewport`)*
- **macro** `language`
- **macro** `language_pack`
- **macro** `message_root`
- **macro** `messages_for`
- **macro** `shortcut`
- **macro** `translations`
- **macro** `tw`
- **trait** `Component` — items (2) view, into_component_view *(also `craft_ui::rx::Component`, `craft_ui::prelude::Component`)*

### `craft_ui::a11y`

- **constant** `ROOT`
- **enum** `Autocomplete` — variants List, Inline, Both · methods (1) aria
- **enum** `CurrentKind` — variants Page, Step, Date, Time, Location, Item · methods (1) aria
- **enum** `ExhaustiveLabel` — variants Message, None
- **enum** `Label` — variants Message, Text, Unknown, None · methods (2) message, try_into_exhaustive
- **enum** `MenuDismissal` — variants Menu, Context
- **enum** `Orientation` — variants Horizontal, Vertical · methods (1) aria
- **enum** `Popup` — variants Menu, Listbox, Tree, Grid, Dialog · methods (1) aria
- **enum** `Role` — variants Button, Link, Heading, Text, TextInput, Checkbox, Switch, List, ListItem, Image, Dialog, AlertDialog, Alert, Radio, RadioGroup, Slider, SpinButton, ProgressBar, Meter, Tab, TabList, TabPanel, Navigation, Menu, MenuItem, MenuItemCheckbox, MenuItemRadio, Listbox, Option, Combobox, Table, Row, ColumnHeader, Cell, Grid, GridCell, TreeGrid, RowGroup, RowHeader, Insertion, Deletion, Tree, TreeItem, Separator, Region, ScrollRegion, Group, Application, Presentation, Status, Log, MenuBar, Toolbar, Main, Banner, ContentInfo, Complementary, Form, Search, Searchbox, Tooltip · methods (11) aria, as_exhaustive, from_aria, in_a_set, into_exhaustive, is_landmark, labeled, named, named_by_content, operated_by_keyboard, owns_active_descendant *(also `craft_ui::prelude::Role`)*
- **enum** `Sort` — variants Ascending, Descending, Other · methods (1) aria
- **enum** `State` — variants Checked, Selected, Expanded, Disabled, Hover, Pressed, Focus, FocusVisible, FocusWithin, Indeterminate, Open, Invalid, Placeholder, Dragging, ReadOnly, Required, Multiline, Busy, ActiveDescendant, Current, ArrowsOnly · constants ALL · methods (5) as_exhaustive, group, has, into_exhaustive, peer · implements BitAnd, BitOr, Names, Not *(also `craft_ui::prelude::State`)*
- **enum** `Untyped` — variants Text, Unknown
- **function** `to_json` — (nodes)
- **struct** `A11yNode` — fields id, parent, role, name, description, bounds, focusable, skip_tab, focused, checked, mixed, selected, expanded, disabled, invalid, read_only, required, multiline, value, value_step, value_text, orientation, level, pos_in_set, size_of_set, is_active_descendant, active_descendant, clickable, focus_declined, has_popup, controls, labelled_by, also_labelled_by, own_label, live_assertive, described_by, also_described_by, details, autocomplete, editable_text, password, rtl, href, live, scroll, structure, busy, multiselectable, current, current_kind, role_description · methods (2) key, label_message
- **struct** `Declared` — fields orientation, multiselectable, top_layer, level, value_step, set_position, focus_declined, has_popup, autocomplete, editable_text, password, lends, structure, labelled_by, label_source_keeps_own, live_assertive, blocks_submit, submits, pages, named_by_anchor, named_by_controller, current_kind, closes_on_scroll, menu_dismissal, menu_release_item, roving_radios
- **struct** `MessageKey`
- **struct** `Retained` — methods (3) new, reset, update
- **struct** `Semantic` — fields id, role, label, states, children · methods (2) find, walk *(also `craft_ui::prelude::Semantic`)*
- **struct** `Semantics` — fields role, checked, selected, expanded, disabled, invalid, read_only, required, value, mixed, multiline, active_descendant, busy, current, declared
- **struct** `States` — fields focusable, focused, checked, mixed, selected, expanded, disabled, invalid, read_only, required, multiline, value, value_step, value_text, orientation, level, set_position, active_descendant, description, href
- **struct** `Structure` — fields level, row_index, row_count, col_index, col_count, col_span, sort · implements Display
- **struct** `TextContrast` — fields text, color, background, ratio, large · methods (1) meets_aa
- **struct** `TreeUpdate` — fields root, nodes, removed, focus · methods (2) is_empty, to_json
- **struct** `UpdateNode` — fields node, children

### `craft_ui::a11y::aria`

- **function** `matches` — (nodes, template)
- **function** `snapshot` — (nodes)

### `craft_ui::a11y::audit`

- **enum** `Rule` — variants ButtonName, LinkName, Label, ToggleName, CommandName, ProgressBarName, DialogName, ImageAlt, KeyboardFocus, FocusRole, FocusOrder, ColorContrast, LandmarkUnique · constants ALL · methods (5) description, help_uri, id, tags, unnamed
- **function** `contrast` — (texts)
- **function** `describe` — (node)
- **function** `tab_stop` — (node)
- **function** `to_sarif` — (findings, artifact)
- **function** `tree` — (nodes)
- **struct** `Finding` — fields rule, message, context, key, bounds · methods (3) at, diagnostic, new · implements Display

### `craft_ui::app`

- **enum** `Target` — variants Id, IdText, Text, Part, Named, Point, Role · implements From *(also `craft_ui::prelude::Target`)*
- **enum** `Wakeup` — variants Frame, At, Idle
- **function** `animation_time` — () *(also `craft_ui::prelude::animation_time`)*
- **function** `outside` — (work, then)
- **function** `settle` — () *(also `craft_ui::prelude::settle`)*
- **struct** `Harness` — methods (59) accessibility, accessibility_diagnostics, advance, announced, announcements, aria_snapshot, assert_aria_snapshot, audit, background, bounds, char_rects, click, click_with, component, computed_style, drag, drag_by, drop_files, element, element_count, exists, focus, frame, hover, in_state, inspect, is_focused, message_inks, next_wakeup, paint, paint_of, paint_shifted, play, pointer_down, pointer_move, pointer_up, press, press_shortcut, press_with, resize, reveal, right_click, rx, save_svg, scroll, semantics, svg, text, text_contrasts, text_inks, text_input_state, texts, theme_at, try_text, type_text, untranslated_texts, value, within, work · implements Drop, Host *(also `craft_ui::prelude::Harness`)*
- **struct** `RoleTarget` — implements Display, From
- **struct** `Within` — methods (4) bounds, click, exists, hover

### `craft_ui::components`

- **constant** `MAX_ELLIPSIS_MENU_PAGES`
- **enum** `AlertVariant` — variants Neutral, Info, Success, Warning, Error · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `ButtonVariant` — variants Primary, Secondary, Danger, Warning, Success, Info, Ghost, Link, Text · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `CloseReason` — variants Escape, Backdrop, CloseButton, Swipe, Action · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `DescriptionLayout` — variants Horizontal, Vertical · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `DialogEntrance` — variants SlideDown, Fade, FadeSlide, None · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `Edge` — variants Left, Right, Top, Bottom · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `GroupBoxVariant` — variants Normal, Fill, Outline · constants ALL · methods (3) as_exhaustive, from_str, into_exhaustive
- **enum** `IconName` — variants Check, Close, Plus, Minus, ChevronDown, ChevronUp, ChevronLeft, ChevronRight, ChevronsUpDown, ChevronsLeft, ChevronsRight, Search, Menu, Ellipsis, EllipsisVertical, Info, CircleAlert, TriangleAlert, CircleCheck, CircleX, Circle, Loader, Eye, EyeOff, Calendar, Clock, User, Settings, Sun, Moon, Bell, Copy, Trash, Pencil, Star, Heart, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, PanelLeft, PanelRight, PanelBottom, Inbox, Folder, FolderOpen, File, ExternalLink, Globe, Mail, Send, Mic, Image, Paperclip, Message, House, LayoutDashboard, Bot, ChartBar, ChartPie, SortAscending, SortDescending, GripVertical, Maximize, Minimize, Smartphone, Bold, Italic, Underline, Code, BookOpen, Palette, Filter, Download, Upload, Refresh, Undo, Redo, Square, Dot, Keyboard, Terminal, Github, Volume, Play, Pause, Building, CreditCard, LogOut, TrendingUp, TrendingDown · methods (3) all, name, path · implements From, IconKey, MessageArg
- **enum** `PaginationItem` — variants Page, Ellipsis
- **enum** `Size` — variants XSmall, Small, Medium, Large · constants ALL · methods (10) as_exhaustive, gap, height, icon, indicator, into_exhaustive, metrics, padding_x, radius, text
- **enum** `TabVariant` — variants Underline, Pill, Segmented, Outline · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `TextKind` — variants H1, H2, H3, H4, Paragraph, Lead, Small, Blockquote, Code · constants ALL · methods (3) as_exhaustive, heading_level, into_exhaustive
- **enum** `TextTone` — variants Default, Muted, Danger, Accent · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `ToastId` — variants Auto, Named · methods (1) named · implements Names
- **enum** `ToastTransitionStatus` — variants Starting, Present, Ending · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **function** `ellipsis_menu_pages` — (hidden, current_page)
- **function** `tooltip_delay` — ()
- **struct** `Glyph` — methods (1) of
- **struct** `KitIcons` — implements IconSet
- **struct** `Notification` — methods (14) action, autohide, error, icon, id, info, kind, neutral, new, no_icon, on_dismiss, success, title, warning
- **struct** `PaginationState` — methods (10) current_page, disabled, is_disabled, items, new, next_page, previous_page, request_page, total_pages, visible_pages
- **trait** `IconKey` — items (3) path, label, mirrored
- **trait** `IconSet` — items (1) path
- **type_alias** `SharedIcons`
- **type_alias** `TagVariant`

### `craft_ui::condition`

- **enum** `Fact` — variants Overflowing, Wrapped, FirstInLine, LastInLine, Line · methods (2) as_exhaustive, into_exhaustive · implements From *(also `craft_ui::prelude::Fact`)*
- **enum** `Pref` — variants Dark, ReducedMotion, HighContrast, CoarsePointer, Print · constants ALL · methods (2) as_exhaustive, into_exhaustive · implements Names *(also `craft_ui::prelude::Pref`)*
- **function** `pref` — (key) *(also `craft_ui::prelude::pref`)*
- **function** `rule` — (f) *(also `craft_ui::prelude::rule`)*
- **struct** `AnyContainer` — methods (4) height_at_least, height_below, width_at_least, width_below *(also `craft_ui::prelude::AnyContainer`)*
- **struct** `Condition` — methods (2) pref, window_below · implements BitAnd, BitOr, From, Not *(also `craft_ui::prelude::Condition`)*
- **struct** `ContainerQuery` — implements From
- **struct** `Rule` — implements When
- **trait** `ContainerQueries` — items (4) width_below, width_at_least, height_below, height_at_least *(also `craft_ui::prelude::ContainerQueries`)*
- **trait** `StyleWhen`
- **trait** `When`

### `craft_ui::debug`

- **enum** `UpdateKind` — variants Paint, Layout, Full, Track
- **function** `flash_updates` — ()
- **function** `record_sites` — (on)
- **function** `set_clips_cut` — (on)
- **function** `set_compositing` — (on)
- **function** `set_flash_updates` — (on)
- **function** `set_pixel_moves` — (on)
- **function** `set_record_layers` — (on)
- **function** `take_updates` — ()
- **function** `take_warnings` — ()
- **struct** `Update` — fields rect, kind, el
- **struct** `Work` — fields layout, painted, reused

### `craft_ui::design`

- **struct** `Design` — methods (6) icons, layout, new, recipe, strings, theme · implements Refine

### `craft_ui::editing`

- **constant** `MAX_CHAR_RECTS`
- **enum** `Autocapitalize` — variants None, Sentences, Words, Characters
- **enum** `EnterAction` — variants Enter, Done, Go, Next, Previous, Search, Send
- **enum** `InputKind` — variants Text, Number, Email, Url, Search, Numeric, Tel
- **enum** `PasswordKind` — variants Current, New
- **enum** `UnderlineStyle` — variants None, Solid, Dotted, Dashed, Wavy
- **function** `byte_of_utf16` — (text, at)
- **function** `char_rects` — (start, end)
- **function** `commit` — (text)
- **function** `compose` — (text)
- **function** `copy_text` — ()
- **function** `cut_text` — ()
- **function** `ime_rect` — ()
- **function** `mark_composition` — (marks)
- **function** `paste` — (text)
- **function** `replace` — (start, end, text, selection)
- **function** `select` — (anchor, caret)
- **function** `text_input_state` — ()
- **function** `utf16_of` — (text, at)
- **function** `word_range_at` — (text, at)
- **struct** `CompositionMark` — fields start, end, style, thick
- **struct** `TextInputState` — fields text, selection, composition, control_rect, selection_rect, editable, multiline, input_kind, password, enter_action, autocapitalize, autocorrect, spellcheck, version

### `craft_ui::env`

- **enum** `ValidationBehavior` — variants Native, Aria *(also `craft_ui::prelude::env::ValidationBehavior`)*
- **function** `get` — (cx, key) *(also `craft_ui::prelude::env::get`)*
- **function** `looks` — () *(also `craft_ui::prelude::env::looks`)*
- **function** `messages` — () *(also `craft_ui::prelude::env::messages`)*
- **function** `provide` — (key, value, children) *(also `craft_ui::prelude::env::provide`)*
- **function** `provide_rule` — (key, rule, children) *(also `craft_ui::prelude::env::provide_rule`)*
- **function** `refine` — (_key, edit, children) *(also `craft_ui::prelude::env::refine`)*
- **function** `refine_from` — (_key, base, edit, children) *(also `craft_ui::prelude::env::refine_from`)*
- **function** `set` — (key, value) *(also `craft_ui::prelude::env::set`)*
- **function** `set_system_language` — (language) *(also `craft_ui::prelude::env::set_system_language`)*
- **function** `window` — (key) *(also `craft_ui::prelude::env::window`)*
- **struct** `AssistiveTouchDrag` — implements EnvKey *(also `craft_ui::prelude::env::AssistiveTouchDrag`)*
- **struct** `ControlSize` — implements EnvKey *(also `craft_ui::prelude::env::ControlSize`)*
- **struct** `Design` — implements EnvKey, Refine *(also `craft_ui::prelude::env::Design`)*
- **struct** `Disabled` — implements EnvKey *(also `craft_ui::prelude::env::Disabled`)*
- **struct** `FallbackSource` — implements EnvKey *(also `craft_ui::prelude::env::FallbackSource`)*
- **struct** `FlashUpdates` — implements EnvKey *(also `craft_ui::prelude::env::FlashUpdates`)*
- **struct** `FontSource` — implements EnvKey *(also `craft_ui::prelude::env::FontSource`)*
- **struct** `Icons` — implements EnvKey *(also `craft_ui::prelude::env::Icons`)*
- **struct** `Invalid` — implements EnvKey *(also `craft_ui::prelude::env::Invalid`)*
- **struct** `Layout` — implements EnvKey *(also `craft_ui::prelude::env::Layout`)*
- **struct** `Locale` — implements EnvKey *(also `craft_ui::prelude::env::Locale`)*
- **struct** `Looks` — constants KEY · implements EnvKey *(also `craft_ui::prelude::env::Looks`)*
- **struct** `Maximized` — implements EnvKey *(also `craft_ui::prelude::env::Maximized`)*
- **struct** `Messages` — constants KEY · implements EnvKey *(also `craft_ui::prelude::env::Messages`)*
- **struct** `Platform` — implements EnvKey *(also `craft_ui::prelude::env::Platform`)*
- **struct** `Pref` — implements EnvKey, From *(also `craft_ui::prelude::env::Pref`)*
- **struct** `PrimaryIsCommand` — implements EnvKey *(also `craft_ui::prelude::env::PrimaryIsCommand`)*
- **struct** `ReadOnly` — implements EnvKey *(also `craft_ui::prelude::env::ReadOnly`)*
- **struct** `ReducedMotion` — implements EnvKey *(also `craft_ui::prelude::env::ReducedMotion`)*
- **struct** `Region` — implements EnvKey *(also `craft_ui::prelude::env::Region`)*
- **struct** `SystemTextHandles` — implements EnvKey *(also `craft_ui::prelude::env::SystemTextHandles`)*
- **struct** `Theme` — implements EnvKey, Refine *(also `craft_ui::prelude::env::Theme`)*
- **struct** `Translation` — implements EnvKey *(also `craft_ui::prelude::env::Translation`)*
- **struct** `Validation` — implements EnvKey *(also `craft_ui::prelude::env::Validation`)*
- **struct** `WindowActive` — implements EnvKey *(also `craft_ui::prelude::env::WindowActive`)*
- **trait** `EnvKey` — items (3) Value, default, SUBTREE *(also `craft_ui::prelude::env::EnvKey`)*
- **trait** `Refine` *(also `craft_ui::prelude::env::Refine`)*

### `craft_ui::events`

- **constant** `CHAR_KEY`
- **constant** `LONG_PRESS_MS`
- **constant** `TOUCH_SLOP`
- **enum** `DragData` — variants Text, Files, App
- **enum** `DragPhase` — variants Start, Move, End
- **enum** `Key` — variants Char, Enter, Escape, Tab, Backspace, Delete, Space, Left, Right, Up, Down, Home, End, PageUp, PageDown, ContextMenu, F · methods (4) as_exhaustive, from_wire, into_exhaustive, wire_code *(also `craft_ui::prelude::Key`)*
- **enum** `MouseButton` — variants Left, Right, Middle · constants ALL · methods (2) as_exhaustive, into_exhaustive *(also `craft_ui::prelude::MouseButton`)*
- **function** `current_press` — ()
- **function** `drop_data` — (x, y, data)
- **function** `flinging` — ()
- **function** `held_button` — ()
- **function** `keep_touch` — ()
- **function** `key_composing` — (key, modifiers)
- **function** `key_down` — (key, modifiers)
- **function** `key_repeat` — (key, modifiers)
- **function** `pointer_cancel` — ()
- **function** `pointer_down` — (x, y, button, modifiers)
- **function** `pointer_leave` — ()
- **function** `pointer_move` — (x, y, modifiers)
- **function** `pointer_move_held` — (x, y, held, modifiers)
- **function** `pointer_up` — (x, y, button, modifiers)
- **function** `pressed_by_touch` — ()
- **function** `set_contact` — (width, height)
- **function** `tabbing_back` — ()
- **function** `touch_cancel` — (t)
- **function** `touch_down` — (x, y, t)
- **function** `touch_move` — (x, y, t)
- **function** `touch_up` — (x, y, t)
- **function** `type_text` — (text)
- **function** `wheel` — (x, y, delta, modifiers)
- **struct** `DragEvent` — fields phase, delta, position, modifiers
- **struct** `DragSlot` — methods (1) set
- **struct** `DropEvent` — fields data, handles, position
- **struct** `Handlers`
- **struct** `KeyEvent` — fields key, modifiers, repeat · methods (4) is, kit_action, runs, stop_propagation *(also `craft_ui::prelude::KeyEvent`)*
- **struct** `Modifiers` — fields shift, control, alt, platform · methods (1) primary *(also `craft_ui::prelude::Modifiers`)*
- **struct** `PointerEvent` — fields position, local, bounds, button, modifiers, pressed, touch · methods (2) stop_propagation, synthetic *(also `craft_ui::prelude::PointerEvent`)*
- **struct** `WheelEvent` — fields position, delta, modifiers · methods (1) stop_propagation *(also `craft_ui::prelude::WheelEvent`)*
- **type_alias** `ClickEvent` *(also `craft_ui::prelude::ClickEvent`)*

### `craft_ui::focus`

- **enum** `Modality` — variants Keyboard, Pointer, Virtual
- **enum** `Restore` — variants Default, Target, Skip
- **function** `first` — (how)
- **function** `landmark` — (forward)
- **function** `landmark_within` — (scope, forward)
- **function** `last` — (how)
- **function** `main_landmark` — ()
- **function** `main_landmark_within` — (scope)
- **function** `next` — (how)
- **function** `previous` — (how)
- **struct** `Move` — fields wrap, tabbable, accept
- **struct** `RestoreContext` — fields default_target, modality

### `craft_ui::highlight`

- **constant** `MAX_HIGHLIGHT_BYTES`
- **enum** `Language` — variants Plain, Rust, Python, JavaScript, Json, Toml, Shell, Yaml, Html, Xml, Css, C, Cpp, ObjectiveC, Go, Java, Ruby, Php, Sql, Markdown · constants ALL · methods (3) from_name, name, names_none
- **enum** `SyntaxTheme` — variants FollowApp, Pinned, Off · methods (1) colors
- **enum** `Token` — variants Comment, String, Number, Keyword, Type, Function
- **function** `describe` — (language, text)
- **function** `per_byte` — (language, text)
- **function** `styled` — (language, text, colors)
- **function** `styled_tokens` — (text, tokens, colors)
- **function** `tokens` — (language, text)
- **struct** `CodeHighlighting` — implements EnvKey
- **struct** `SyntaxColors` — fields keyword, string, number, function, comment · methods (2) app, resolved

### `craft_ui::image`

- **function** `add` — (width, height, rgba)
- **function** `external` — (width, height)
- **function** `is_external` — (image)
- **function** `pixels` — (image)
- **function** `remove` — (image)
- **function** `size` — (image)
- **function** `update` — (image, rgba)
- **function** `version` — (image)
- **struct** `ImageId`

### `craft_ui::inherit`

- **enum** `Inherit` — variants From, Nearest · constants DEFAULT · implements From *(also `craft_ui::prelude::Inherit`)*
- **enum** `Lookup` — variants Parent, Offering, Scope *(also `craft_ui::prelude::Lookup`)*
- **enum** `Terminal` — variants Root, Value *(also `craft_ui::prelude::Terminal`)*

### `craft_ui::input`

- **enum** `Edge` — variants Center, Top, Bottom, Left, Right
- **enum** `Input` — variants Click, A11yActivate, A11yFocus, AssistiveLongPress, RightClick, ShiftClick, Hover, HoverWithModifiers, Press, Type, Scroll, Wait, Resize, PointerMove, PointerLeave, PointerDown, PointerUp, Wheel, Touch, Compose, Commit, Paste, ReplaceText, Tap, LongPress, TouchDrag, MarkComposition, SelectText, FileDragPreview, DropFiles, DragTo, Release, ReleaseWithModifiers, Hold, TouchHold, LiftNear, Cancel, Repeat, Composing, Contact, TouchMove, Window, Blur, Copy, Cut, DropOn · methods (1) parse · implements Display
- **enum** `TouchPhase` — variants Start, Move, End, Cancel
- **function** `replay` — (host, lines)
- **struct** `Recorder` — methods (4) host, into_parts, lines, new · implements Host
- **trait** `Host` — items (2) send, semantics

### `craft_ui::intl`

- **enum** `DatePart` — variants MonthYear, Month, Year, Weekday
- **enum** `DateStyle` — variants Short, Medium, Long, Full
- **enum** `ListKind` — variants And, Or, Unit
- **enum** `PluralCategory` — variants Zero, One, Two, Few, Many, Other · implements From
- **enum** `Weekday` — variants Monday, Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday
- **function** `date` — (date, style)
- **function** `date_in` — (region, date, style)
- **function** `date_part` — (date, part)
- **function** `date_part_in` — (region, date, part)
- **function** `direction` — (text)
- **function** `direction_at` — (text, byte, base)
- **function** `first_weekday` — ()
- **function** `first_weekday_in` — (region)
- **function** `fold` — (text)
- **function** `line_direction` — (text, line, base)
- **function** `list` — (items, kind)
- **function** `list_in` — (region, items, kind)
- **function** `number` — (quantity)
- **function** `number_in` — (region, quantity)
- **function** `ordinal` — (language, quantity)
- **function** `plural` — (language, quantity)
- **function** `region` — ()
- **struct** `Catalog` — methods (4) languages, negotiate, new, with
- **struct** `Date` — methods (10) add_days, add_months, day, days_in_month, days_since, first_of_month, month, new, weekday, year · implements DateFieldValue, IntoBinding, MessageArg
- **struct** `Language` — methods (4) chain, english, parse, tag
- **struct** `LanguageError`
- **struct** `Negotiated` — methods (1) languages · implements Strings
- **struct** `Quantity` — methods (2) decimal, shortest · implements From, MessageArg
- **struct** `TimeZone` — methods (3) name, parse, utc
- **struct** `ZonedDateTime` — methods (9) at, date, from_unix_seconds, offset_seconds, system_now, time, time_zone, with_date, with_time_zone · implements DateFieldValue, Display

### `craft_ui::json`

- **enum** `Value` — variants Null, Bool, Number, String, Array, Object, Raw · methods (6) as_str, get, object, str, to_json, write
- **function** `parse` — (text)

### `craft_ui::keymap`

- **enum** `KeymapFileError` — variants Format, Shortcut, UnknownAction · implements Display
- **enum** `KitAction` — variants Dismiss, FocusNext, FocusPrevious, Up, Down, Left, Right, First, Last, ContextMenu, DeleteWordBackward, DeleteWordForward, DeleteToLineStart, DeleteToLineEnd, NextLandmark, PreviousLandmark, MainLandmark · constants ALL · methods (2) as_exhaustive, into_exhaustive · implements Action *(also `craft_ui::prelude::KitAction`)*
- **enum** `ShortcutError` — variants UnknownName, Key
- **function** `bind` — (shortcut, action)
- **function** `load` — (file)
- **function** `rebind` — (action, shortcuts)
- **function** `register` — (name, action)
- **function** `reset` — ()
- **function** `save` — ()
- **function** `shortcut_for` — (action)
- **function** `shortcut_named` — (name)
- **function** `unbind` — (shortcut)
- **struct** `BindingSpec` — fields keystrokes, action_name, context
- **struct** `ContextKeymap` — methods (3) name, shortcut_for, shortcut_named
- **struct** `KeymapFile` — methods (8) add, bindings, context, from_json, keymaps, load_json, new, to_json
- **struct** `KeymapSection` — fields context, bindings · methods (3) get, new, with_context
- **struct** `Shortcut` — methods (20) alt, apple_only, caps, caps_written, command, composes, control, key, matches, modifiers, new, parse, primary, repeating, repeats, shift, symbols, text, while_composing, written *(also `craft_ui::prelude::Shortcut`)*
- **trait** `Action` — items (1) default_shortcut *(also `craft_ui::prelude::Action`)*

### `craft_ui::looks`

- **constant** `AVATAR_TINTS`
- **enum** `AccordionPart` — variants Root, Divider, Header, Chevron, Body · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `AvatarKind` — variants Initials, Placeholder, Count · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `BadgeMark` — variants Dot, Icon, Count · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `BreadcrumbPart` — variants Root, Step, Current, Separator · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `CardPart` — variants Root, Header, Content, Heading, Title, Description, Body, Footer · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `ChoicePart` — variants Row, Box, Track, Thumb, Circle, Dot · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `DescriptionListPart` — variants Root, Row, Cell, Label, Value, Divider · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `EmptyPart` — variants Root, Header, Title, Description, Actions · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `GroupBoxPart` — variants Root, Title, Body · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `LabelPart` — variants Root, Secondary, Required · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `ListPart` — variants MenuItem, Option, ItemIcon, Separator, Label, Empty · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `OtpPart` — variants Root, Cell · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `RatingPart` — variants Root, Cell, Star · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `SelectPart` — variants Trigger, Placeholder, Chevron, Option · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `SeparatorPart` — variants Line, Labeled · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `SliderPart` — variants Root, Track, Fill, Thumb · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `StepPhase` — variants Done, Current, Next · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `StepperPart` — variants Item, Step, Marker, Text, Title, Description, Line · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `SurfaceKind` — variants Popover, Menu, Listbox, Tooltip, HoverCard, Dialog, Sheet, Toast · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `TabPart` — variants Bar, List, Tab · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `TextInputPart` — variants Field, Selection, Placeholder, Caret · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **function** `avatar_side` — (size)
- **struct** `Accordion` — implements Recipe, Styleable
- **struct** `AccordionOptions` — fields bordered, part
- **struct** `Alert` — implements Recipe, Styleable
- **struct** `AlertOptions` — fields variant, icon
- **struct** `Avatar` — implements Recipe, Styleable
- **struct** `AvatarOptions` — fields kind, size, tint
- **struct** `Badge` — implements Recipe, Styleable
- **struct** `BadgeOptions` — fields mark, color
- **struct** `Breadcrumb` — implements Recipe, Styleable
- **struct** `Button` — implements Recipe, Styleable
- **struct** `ButtonOptions` — fields variant, outline, size, compact, icon_only
- **struct** `Card` — implements Recipe, Styleable
- **struct** `Choice` — implements Recipe, Styleable
- **struct** `DescriptionList` — implements Recipe, Styleable
- **struct** `DescriptionListOptions` — fields part, bordered
- **struct** `Empty` — implements Recipe, Styleable
- **struct** `FocusIndicator` — implements Recipe, Styleable
- **struct** `GroupBox` — implements Recipe, Styleable
- **struct** `GroupBoxOptions` — fields variant, part
- **struct** `Kbd` — implements Recipe, Styleable
- **struct** `Label` — implements Recipe, Styleable
- **struct** `Link` — implements Recipe, Styleable
- **struct** `List` — implements Recipe, Styleable
- **struct** `Otp` — implements Recipe, Styleable
- **struct** `Progress` — implements Recipe, Styleable
- **struct** `Rating` — implements Recipe, Styleable
- **struct** `Select` — implements Recipe, Styleable
- **struct** `Separator` — implements Recipe, Styleable
- **struct** `Skeleton` — implements Recipe, Styleable
- **struct** `Slider` — implements Recipe, Styleable
- **struct** `StatusBar` — implements Recipe, Styleable
- **struct** `Stepper` — implements Recipe, Styleable
- **struct** `StepperOptions` — fields part, phase, vertical
- **struct** `Surface` — implements Recipe, Styleable
- **struct** `Tabs` — implements Recipe, Styleable
- **struct** `TabsOptions` — fields variant, part
- **struct** `Tag` — implements Recipe, Styleable
- **struct** `TagOptions` — fields variant, size, outline, rounded_full
- **struct** `TextInput` — implements Recipe, Styleable
- **struct** `Toolbar` — implements Recipe, Styleable
- **struct** `Typography` — implements Recipe, Styleable
- **struct** `TypographyOptions` — fields kind, tone

### `craft_ui::markdown`

- **enum** `Alert` — variants Note, Tip, Important, Warning, Caution · methods (1) title
- **enum** `Align` — variants None, Left, Center, Right
- **enum** `Block` — variants Heading, Paragraph, Code, Quote, Footnote, List, Rule, Table
- **enum** `Inline` — variants Text, Code, Emphasis, Strong, Strike, Link, Image, FootnoteRef, Break
- **function** `inlines` — (text)
- **function** `parse` — (source)
- **function** `parse_with` — (source, options)
- **function** `plain` — (inlines)
- **function** `runs` — (blocks)
- **struct** `Item` — fields task, blocks
- **struct** `Options` — fields soft_break_as_hard_break, close_partial
- **struct** `Point` — fields run, offset · methods (1) new
- **struct** `Selection` — methods (12) begin, clear, extend, is_empty, new, range, range_in_run, remember, select, select_in_run, selected_text, text · implements IntoBinding

### `craft_ui::motion`

- **enum** `Motion` — variants Instant, Fast, Normal, Slow, Dialog, ToastEnter, ToastExit, TooltipDelay · constants ALL · methods (4) as_exhaustive, into_exhaustive, is_delay, ms · implements Names *(also `craft_ui::prelude::Motion`)*
- **function** `reduced_motion` — ()
- **struct** `MotionTokens` — fields fast, normal, slow, dialog, toast_enter, toast_exit, tooltip_delay, distance_short · methods (1) duration
- **struct** `Props` — constants COLORS, OPACITY, TRANSFORM · methods (1) contains · implements BitOr *(also `craft_ui::prelude::Props`)*

### `craft_ui::name`

- **enum** `Part` — variants Trigger, Content, Close, Ok, Cancel, List, Search, Item, Page, Previous, Next, Ellipsis, Toaster · methods (2) as_exhaustive, into_exhaustive · implements Names *(also `craft_ui::prelude::Part`, `craft_ui::prelude::name::Part`)*
- **struct** `Id` — methods (7) child, get, last, new, parent, starts_with, within · implements Display, From *(also `craft_ui::prelude::Id`, `craft_ui::prelude::name::Id`)*
- **struct** `NameId` *(also `craft_ui::prelude::name::NameId`)*
- **trait** `Message` — items (8) english, english_part, catalog_key, schema, namespaces, encode, decode, from_message *(also `craft_ui::prelude::Message`, `craft_ui::prelude::name::Message`)*
- **trait** `Name` *(also `craft_ui::prelude::name::Name`)*
- **trait** `Names` *(also `craft_ui::prelude::Names`, `craft_ui::prelude::name::Names`)*

### `craft_ui::name::kind`

- **enum** `Area` *(also `craft_ui::prelude::kind::Area`, `craft_ui::prelude::name::kind::Area`)*
- **enum** `Container` *(also `craft_ui::prelude::kind::Container`, `craft_ui::prelude::name::kind::Container`)*
- **enum** `Group` *(also `craft_ui::prelude::kind::Group`, `craft_ui::prelude::name::kind::Group`)*
- **enum** `Id` — implements Names *(also `craft_ui::prelude::kind::Id`, `craft_ui::prelude::name::kind::Id`)*
- **enum** `Notification` *(also `craft_ui::prelude::kind::Notification`, `craft_ui::prelude::name::kind::Notification`)*
- **enum** `Peer` *(also `craft_ui::prelude::kind::Peer`, `craft_ui::prelude::name::kind::Peer`)*
- **enum** `Pref` — implements Names *(also `craft_ui::prelude::kind::Pref`, `craft_ui::prelude::name::kind::Pref`)*
- **enum** `State` — implements Names *(also `craft_ui::prelude::kind::State`, `craft_ui::prelude::name::kind::State`)*
- **struct** `Token` — implements Names *(also `craft_ui::prelude::kind::Token`, `craft_ui::prelude::name::kind::Token`)*

### `craft_ui::platform`

- **enum** `WindowControls` — variants Drawn, System, None
- **enum** `WindowOp` — variants Minimize, ToggleMaximize, Close, Move
- **function** `copy` — (text)
- **function** `now` — ()
- **function** `primary_is_command` — ()
- **function** `request_paste` — ()
- **function** `take_clipboard_requests` — ()
- **function** `take_open_requests` — ()
- **function** `take_paste_request` — ()
- **function** `take_window_ops` — ()
- **function** `today` — ()
- **function** `window` — (op)
- **function** `window_controls` — ()
- **struct** `Requests` — implements Platform
- **trait** `Platform` — items (10) open_url, pick_files, primary_is_command, write_clipboard, request_paste, long_press_feedback, window, today, now, window_controls

### `craft_ui::recipe`

- **enum** `LookSource` — variants Kit, Provided
- **struct** `Headless` — implements Recipe
- **struct** `Kit` — implements Recipe
- **struct** `Look` — fields base, hover, active, focus, selected, disabled, source · methods (6) active, disabled, focus, hover, interactions, selected · implements ContainerStyle, GridStyle, SequenceStyle, Styled
- **trait** `Recipe` — items (1) look
- **trait** `Styleable` — items (1) Options
- **type_alias** `SharedRecipe`

### `craft_ui::remote`

- **function** `parse_locale` — (name)
- **function** `request` — (id, method, params)
- **function** `respond` — (harness, message)

### `craft_ui::remote::code`

- **constant** `FAILED`
- **constant** `INVALID_PARAMS`
- **constant** `INVALID_REQUEST`
- **constant** `METHOD_NOT_FOUND`
- **constant** `PARSE`

### `craft_ui::render`

- **enum** `Composite` — variants Blend, Solid, Split · methods (2) alpha, rim
- **enum** `PaintOp` — variants PushTransform, Quad, Glyphs, Path, Icon, Image, PushClip, PushLayer, PopClip, Shift · methods (4) as_exhaustive, into_exhaustive, over_layer, wire_code
- **enum** `PathCommand` — variants MoveTo, LineTo, QuadTo, CubicTo, ArcTo, Close · methods (3) as_exhaustive, into_exhaustive, wire_code
- **function** `corner_radii` — (width, height, radius)
- **function** `to_svg` — (scene, width, height, background, outline)
- **function** `within_corners` — (rect, radii, x, y)
- **function** `within_shape` — (rect, radii, corners, x, y)
- **struct** `Frame` — fields moves, damage, passes, full, layers, retired, composited, composite · methods (2) ops, resolved
- **struct** `LayerFrame` — fields id, clear, evict, tiles, damage, passes, offset, clip, composite
- **struct** `LayerTransform` — fields matrix, origin · methods (3) covering, point, source
- **struct** `Open` — fields clip, alpha, depth
- **struct** `PixelMove` — fields src, by · methods (1) dst
- **struct** `Scene` — fields ops, glyphs · methods (8) colors, glyphs_of, icons, is_empty, iter, len, replay, resolved
- **trait** `Backend` — items (3) draw, push, pop

### `craft_ui::render::damage`

- **constant** `MAX_RECTS`
- **function** `add_damage` — (damage, r)
- **function** `includes_rect` — (outer, inner)
- **function** `intersection` — (a, b)
- **function** `intersects` — (a, b)
- **function** `is_empty` — (r)
- **function** `meets_damage` — (damage, r)
- **function** `subtract` — (r, cut, out)
- **function** `union` — (a, b)
- **function** `within_damage` — (damage, r)
- **struct** `IRect` — fields x0, y0, x1, y1

### `craft_ui::render::damage::partition`

- **function** `clip_changes` — (a, b)
- **function** `disjoint` — (requests)
- **function** `outside` — (r, holes)

### `craft_ui::render::outline`

- **constant** `GRID`
- **constant** `HEADER`
- **constant** `MAX_BANDS`
- **enum** `Element` — variants Move, Line, Quad, Cubic, Close
- **function** `cover` — (words, at, half)
- **function** `extent` — (elements)
- **function** `fill_pieces` — (elements, units)
- **function** `fill_pieces_raw` — (elements, units)
- **function** `fill_record` — (pieces, units)
- **function** `glyph_elements` — (words)
- **function** `intersect_monotonic` — (c0, c1, c2, target)
- **function** `overlaps` — (pieces)
- **function** `resolve_overlaps` — (pieces)
- **function** `scanline_sweep` — (size, offset, a, b, c)
- **function** `stroke_record` — (segments, units)
- **function** `units_for` — (extent)
- **struct** `Record` — fields words, bounds

### `craft_ui::render::shape`

- **function** `concentric` — (outer, outer_radii, inner)
- **function** `exponent` — (n)
- **struct** `Shape` — fields rect, radii, corners · methods (6) boundary, contains, new, support, with_corners, within_corners

### `craft_ui::render::soft`

- **function** `render_lines` — (scene, width, height, background, glyphs, outline, line, emit)
- **function** `rgb565` — (c)
- **struct** `Glyphs` — methods (3) is_empty, len, new

### `craft_ui::render::sweep`

- **constant** `MAX_COORD`
- **function** `band_span` — (lo, hi, origin, height, count)
- **function** `clamp_between` — (m, a, b)
- **function** `flat` — (q)
- **function** `line_quad` — (p0, p2)
- **function** `monotone_pieces` — (q)
- **function** `split_turn` — (q, y)
- **function** `tame` — (q)
- **struct** `Quad` — fields p0, p1, p2

### `craft_ui::render::tiles`

- **constant** `MAX_TILE`
- **constant** `REACH`
- **constant** `TILE`
- **function** `retile` — (tiles, damage, keep, ahead, view, evict)
- **function** `tile_rect` — (t)

### `craft_ui::rx`

- **enum** `Align` — variants Start, End, Nearest
- **enum** `ResourcePolicy` — variants Together, Deferred, Clear *(also `craft_ui::prelude::ResourcePolicy`)*
- **function** `access` — (decide) *(also `craft_ui::rx::access::access`, `craft_ui::prelude::access`)*
- **function** `action` — (cx, action) *(also `craft_ui::prelude::action`)*
- **function** `button` — ()
- **function** `callback` — (f)
- **function** `callback_with` — (f)
- **function** `column` — () *(also `craft_ui::prelude::column`)*
- **function** `dark` — (cx)
- **function** `div` — () *(also `craft_ui::prelude::div`)*
- **function** `dynamic` — (key, build) *(also `craft_ui::prelude::dynamic`)*
- **function** `dynamic_element` — (key, build) *(also `craft_ui::prelude::dynamic_element`)*
- **function** `enter` — (cx, owner, f)
- **function** `for_each` — (items) *(also `craft_ui::prelude::for_each`)*
- **function** `for_each_in` — (shown) *(also `craft_ui::prelude::for_each_in`)*
- **function** `grid` — () *(also `craft_ui::prelude::grid`)*
- **function** `icon` — (key)
- **function** `id_scope` — (key, view) *(also `craft_ui::prelude::id_scope`)*
- **function** `label` — (words) *(also `craft_ui::prelude::label`)*
- **function** `listen` — () *(also `craft_ui::prelude::listen`)*
- **function** `live_view` — (build) *(also `craft_ui::prelude::live_view`)*
- **function** `look` — (options) *(also `craft_ui::prelude::look`)*
- **function** `loop_time` — (cx)
- **function** `mount` — (at, app)
- **function** `outer` — (cx)
- **function** `portal` — (view) *(also `craft_ui::prelude::portal`)*
- **function** `pref` — (cx, key)
- **function** `row` — () *(also `craft_ui::prelude::row`)*
- **function** `rows` — (shown) *(also `craft_ui::prelude::rows`)*
- **function** `run_action` — (action)
- **function** `set_task_waker` — (wake)
- **function** `show` — (when) *(also `craft_ui::prelude::show`)*
- **function** `spacer` — () *(also `craft_ui::prelude::spacer`)*
- **function** `span` — (text) *(also `craft_ui::prelude::span`)*
- **function** `staged` — (start) *(also `craft_ui::prelude::staged`)*
- **function** `style` — ()
- **function** `switch` — (key) *(also `craft_ui::prelude::switch`, `craft_ui::prelude::switch::switch`)*
- **function** `text` — (f) *(also `craft_ui::prelude::text`)*
- **function** `text_of` — (f) *(also `craft_ui::prelude::text_of`)*
- **function** `time` — (cx)
- **function** `top` — (cx, tops, index)
- **function** `try_staged` — (start, done) *(also `craft_ui::prelude::try_staged`)*
- **function** `view` — (component) *(also `craft_ui::prelude::view`)*
- **struct** `ActionBuilder` — methods (1) requires
- **struct** `AsyncItems` — fields items · methods (6) get, has_more, is_loading, load_more, loads, reload
- **struct** `At` — methods (6) anchored, at_point, gap, overlay, overlay_with, window_center *(also `craft_ui::prelude::At`)*
- **struct** `Authorized` — methods (1) run
- **struct** `Capabilities` — methods (4) apply, apply_when, set_scroll_handle, viewport *(also `craft_ui::prelude::Capabilities`)*
- **struct** `CaretPlaces` — methods (1) at
- **struct** `Click` — implements On *(also `craft_ui::prelude::Click`)*
- **struct** `Clipboard` — methods (4) new, on_cut, on_paste, text
- **struct** `Dismiss` — implements On *(also `craft_ui::prelude::Dismiss`)*
- **struct** `Drag` — implements On *(also `craft_ui::prelude::Drag`)*
- **struct** `DragCancel` — implements On *(also `craft_ui::prelude::DragCancel`)*
- **struct** `Dropped` — implements On *(also `craft_ui::prelude::Dropped`)*
- **struct** `Element` — methods (99) aria_active_descendant, aria_also_described_by_ref, aria_autocomplete, aria_busy, aria_controls, aria_current, aria_described_by_ref, aria_description, aria_description_with, aria_details_ref, aria_haspopup, aria_label, aria_label_with, aria_labelled_by, aria_labelled_by_ref, aria_labelled_by_ref_with_own, aria_labelled_by_refs, aria_level, aria_multiline, aria_multiselectable, aria_orientation, aria_role_description, aria_set_position, aria_set_position_with, aria_structure, aria_structure_with, aria_top_layer, aria_value, aria_value_step, aria_value_text, arrow_navigation, auto_focus, bounds, bounds_in_content, cancel_press_on_exit, checked, child, children, clipboard, closes_on_scroll, container, containing_focus_scope, disabled, drag_data, expanded, filled, flash_updates, flash_updates_with, focus_group, focus_scope, focusable, group, href, id, image, indeterminate, inert, initial_focus, keeps_focus_on_press, keeps_focus_outside, keymap, lend_to_control, live, live_assertive, look, modal, named, named_by_anchor, named_by_controller, node_ref, not_focusable, on, on_long_press, overflow_scroll, overflow_x_scroll, overflow_y_scroll, paint, part, peer, place, provide, provide_rule, refine, restore_focus_to, restore_focus_with, restoring_focus_scope, role, scroll_both, scroll_offset, scroll_range, scroll_x, scroll_y, selected, shortcut, state, style_with, tab_stop, transition, when · implements Accessible, ContainerStyle, DragPreview, From, GridStyle, Scrollable, SequenceStyle, Styled *(also `craft_ui::prelude::Element`)*
- **struct** `EntryRow` — fields cx, item, index, presence *(also `craft_ui::prelude::EntryRow`)*
- **struct** `Focus` — implements On *(also `craft_ui::prelude::Focus`)*
- **struct** `FocusHandle` — methods (4) is_focused, request, reveal, within *(also `craft_ui::prelude::FocusHandle`)*
- **struct** `FocusWithin` — implements On *(also `craft_ui::prelude::FocusWithin`)*
- **struct** `ForEach` — methods (7) empty, key, pairs, presence, row, row_element, virtualized
- **struct** `ForEachIn` — methods (6) empty, presence, row, row_element, template, virtualized
- **struct** `Group` — implements Order, Shown *(also `craft_ui::prelude::Group`)*
- **struct** `Groups` — methods (3) group, keys_in, len_in *(also `craft_ui::prelude::Groups`)*
- **struct** `HostCell` — methods (5) get, new, peek, set, update *(also `craft_ui::prelude::HostCell`)*
- **struct** `Hover` — implements On *(also `craft_ui::prelude::Hover`)*
- **struct** `Item` — methods (1) key · implements Index
- **struct** `KeyDown` — implements On *(also `craft_ui::prelude::KeyDown`)*
- **struct** `KeyedVirtualList` — fields offset · methods (5) anchor_end, handle, id, top_of, tops · implements Accessible, Component, Scrollable, Styled
- **struct** `ListHandle` — methods (13) at_end, content_height, extent, focus, index_of, is_empty, len, scroll_by, scroll_to, scroll_to_end, viewport_height, visible, visible_keys
- **struct** `Listen` — implements On
- **struct** `Live` — methods (4) is_closed, is_loading, latest, reload *(also `craft_ui::prelude::Live`)*
- **struct** `Made`
- **struct** `MouseDown` — implements On *(also `craft_ui::prelude::MouseDown`)*
- **struct** `MouseMove` — implements On *(also `craft_ui::prelude::MouseMove`)*
- **struct** `MouseUp` — implements On *(also `craft_ui::prelude::MouseUp`)*
- **struct** `Outer` — implements Place, PlaceMut
- **struct** `Owner`
- **struct** `Page` — fields items, cursor · methods (2) last, more
- **struct** `Presence` — methods (2) leaving, progress *(also `craft_ui::prelude::Presence`)*
- **struct** `Resource` — fields value, pending · methods (7) is_fetching, is_loading, is_pending, latest, loaded, loading, reload
- **struct** `Row` — fields cx, item, index, presence *(also `craft_ui::prelude::Row`)*
- **struct** `RowIndex` — implements From, Index
- **struct** `ScrollHandle` — methods (1) within · implements ScrollControl *(also `craft_ui::prelude::ScrollHandle`)*
- **struct** `Selection` — methods (6) contains_key, get, is_empty, keys, len, range · implements Order, Query, Shown *(also `craft_ui::prelude::Selection`)*
- **struct** `Shared` — methods (7) get, insert, is_empty, len, new, remove, update
- **struct** `Show` — methods (5) otherwise, otherwise_element, presence, then, then_element · implements Component, Styled
- **struct** `Slice` — methods (1) keys · implements Shown *(also `craft_ui::prelude::Slice`)*
- **struct** `Span` — methods (10) font, font_bold, font_medium, font_mono, font_semibold, font_weight, italic, line_through, text_color, underline *(also `craft_ui::prelude::Span`)*
- **struct** `Sub` — implements Deref, DerefMut *(also `craft_ui::prelude::Sub`)*
- **struct** `Submit` — implements On *(also `craft_ui::prelude::Submit`)*
- **struct** `Switch` — methods (9) case, case_or_default, child, content_case, content_match, content_or_default, id, item, unmount_hidden · implements Component, Styled *(also `craft_ui::prelude::switch::Switch`)*
- **struct** `SwitchItem` — methods (1) on · implements Aligns, Grows, ItemOps, Margins, Orders *(also `craft_ui::prelude::SwitchItem`, `craft_ui::prelude::switch::SwitchItem`)*
- **struct** `Template` — fields item, _within *(also `craft_ui::prelude::Template`)*
- **struct** `Text` — methods (9) data, element, into_words, is_untranslated, part, spans, style_arg, untranslated, words · implements Deref, From *(also `craft_ui::prelude::Text`)*
- **struct** `Tops`
- **struct** `Typed` — implements On *(also `craft_ui::prelude::Typed`)*
- **struct** `Ui` — methods (66) action, animated, animated_from, animated_with, async_items, async_items_cancellable, atomic, atomic_with, bounds_cell, caret_places_cell, catch, count, derive, derive_in_place, distinct, effect, emit, enable, family, filter, filter_narrowing, first, focus_handle, group_by, handler, join, keyed, loading, map, members, model_ref, node_ref, on_change, on_close_request, on_open, on_settled, optimistic, partition, place, project, reader, reader_with, recursive_family, resource, resource_cancellable, resource_with_policy, scroll_handle, scroll_range_cell, select, shared, sort_by, spawn_cancellable, spawn_task, start_action, stream, subscribe, sum, task, this, translated_draft, translated_input, when_ready, which, window, window_below, writable · implements Deref, DerefMut *(also `craft_ui::prelude::Ui`)*
- **struct** `View` — methods (4) empty, provide, provide_rule, refine · implements From, Styled *(also `craft_ui::prelude::View`)*
- **struct** `VirtualIn` — methods (2) row, template
- **struct** `Wheel` — implements On *(also `craft_ui::prelude::Wheel`)*
- **trait** `Accessible` — items (2) accessibility_label, accessibility_description *(also `craft_ui::prelude::Accessible`)*
- **trait** `AppEvent` — items (1) BUBBLES *(also `craft_ui::prelude::AppEvent`)*
- **trait** `Branch` — items (3) Then, Else, branch
- **trait** `CapabilityTarget` — items (1) capabilities_mut *(also `craft_ui::prelude::CapabilityTarget`)*
- **trait** `Children` — items (1) add_to *(also `craft_ui::prelude::Children`)*
- **trait** `DragPreview` — items (2) Item, drag_preview *(also `craft_ui::rx::drag::DragPreview`, `craft_ui::prelude::DragPreview`)*
- **trait** `Focusable` — items (3) focus_handle, autofocus, tab_stop *(also `craft_ui::prelude::Focusable`)*
- **trait** `In` — items (1) within
- **trait** `Interactive` *(also `craft_ui::prelude::Interactive`)*
- **trait** `InteractiveControl` *(also `craft_ui::prelude::InteractiveControl`)*
- **trait** `IntoView` — items (2) into_view, visible_if *(also `craft_ui::prelude::IntoView`)*
- **trait** `ItemText` — items (1) item_text *(also `craft_ui::prelude::ItemText`)*
- **trait** `NamedAction` — items (2) label, icon
- **trait** `Nested` — items (1) nested
- **trait** `On` — items (1) Payload *(also `craft_ui::prelude::On`)*
- **trait** `Place` — items (2) Value, get_in
- **trait** `PlaceMut` — items (1) get_mut_in
- **trait** `Pressable` — items (3) on_press, on_long_press, long_press_duration *(also `craft_ui::prelude::Pressable`)*
- **trait** `Query` — items (4) Key, Value, Rank, Then *(also `craft_ui::prelude::Query`)*
- **trait** `ScopedViewBuilder` *(also `craft_ui::prelude::ScopedViewBuilder`)*
- **trait** `ScrollControl` — items (8) offset, max_offset, scroll_to, scroll_by, scroll_to_top, scroll_to_bottom, is_at_top, is_at_bottom *(also `craft_ui::prelude::ScrollControl`)*
- **trait** `Scrollable` — items (1) scroll_handle *(also `craft_ui::prelude::Scrollable`)*
- **trait** `ScrollableView` *(also `craft_ui::prelude::ScrollableView`)*
- **trait** `Shown`
- **trait** `ViewBuilder` *(also `craft_ui::prelude::ViewBuilder`)*
- **type_alias** `ActionHandle` *(also `craft_ui::prelude::ActionHandle`)*
- **type_alias** `Bind`
- **type_alias** `Brand`
- **type_alias** `Callback`
- **type_alias** `CallbackWith`
- **type_alias** `Chain` *(also `craft_ui::prelude::Chain`)*
- **type_alias** `Child`
- **type_alias** `Ctx` *(also `craft_ui::prelude::Ctx`)*
- **type_alias** `Derived` *(also `craft_ui::prelude::Derived`)*
- **type_alias** `Entry`
- **type_alias** `Family`
- **type_alias** `HandlerId`
- **type_alias** `Input` *(also `craft_ui::prelude::Input`)*
- **type_alias** `Keyed` *(also `craft_ui::prelude::Keyed`)*
- **type_alias** `ModelHandle` *(also `craft_ui::prelude::ModelHandle`)*
- **type_alias** `Mutation` *(also `craft_ui::prelude::Mutation`)*
- **type_alias** `Optimistic`
- **type_alias** `Projection`
- **type_alias** `Scope`
- **type_alias** `TaskHandle` *(also `craft_ui::prelude::TaskHandle`)*
- **type_alias** `TextFn`
- **type_alias** `Which`
- **type_alias** `Writable`

### `craft_ui::rx::access`

- **enum** `Decision` — variants Pending, Allowed, Denied, Unavailable · methods (1) allows · implements From *(also `craft_ui::prelude::Decision`)*
- **function** `gated_view` — (key, decide, build)
- **function** `permission` — (key) *(also `craft_ui::prelude::permission`)*
- **struct** `Access` — methods (9) allowed, allowed_element, denied, denied_element, keyed, pending, pending_element, unavailable, unavailable_element · implements Component
- **struct** `Check` — methods (1) key
- **struct** `Decisions` — methods (7) begin, decision, for_key, invalidate, new, provide, resolve *(also `craft_ui::prelude::Decisions`)*
- **struct** `Resolved` — implements From
- **trait** `Permission` *(also `craft_ui::prelude::Permission`)*

### `craft_ui::rx::collection`

- **enum** `Behavior` — variants Toggle, Replace *(also `craft_ui::rx::collection::selection::Behavior`)*
- **enum** `DisabledBehavior` — variants All, Selection *(also `craft_ui::rx::collection::selection::DisabledBehavior`)*
- **enum** `DropKey` — variants Target, Drop, Cancel, Leave, Ignore *(also `craft_ui::rx::collection::dnd::DropKey`)*
- **enum** `DropLabel` — variants Root, On, Before, Between, After *(also `craft_ui::rx::collection::dnd::DropLabel`)*
- **enum** `DropOperation` — variants Move, Copy, Link, Cancel *(also `craft_ui::rx::collection::dnd::DropOperation`)*
- **enum** `DropPosition` — variants Before, On, After *(also `craft_ui::rx::collection::dnd::DropPosition`)*
- **enum** `DropTarget` — variants Root, Item · methods (6) after, before, is_between, key, on, position *(also `craft_ui::rx::collection::dnd::DropTarget`)*
- **enum** `Escape` — variants Clear, Keep *(also `craft_ui::rx::collection::keys::Escape`)*
- **enum** `FocusMode` — variants Row, Cell *(also `craft_ui::rx::collection::grid::FocusMode`)*
- **enum** `GridKey` — variants Row, Cell, Column · methods (2) column, row · implements Delegate, OrderOf *(also `craft_ui::rx::collection::grid::GridKey`)*
- **enum** `Mode` — variants None, Single, Multiple *(also `craft_ui::rx::collection::selection::Mode`)*
- **enum** `Paging` — variants Ends, Rows, Extents *(also `craft_ui::rx::collection::delegate::Paging`)*
- **enum** `Phase` — variants Idle, Loading, LoadingMore, Loaded, Failed *(also `craft_ui::rx::collection::load::Phase`)*
- **enum** `Picked` — variants Keys, All · methods (4) has, is_empty, keys, none · implements FromIterator, IntoBinding, MemberSet, SelectionValue *(also `craft_ui::rx::collection::selection::Picked`)*
- **enum** `Pointer` — variants Mouse, Touch, Keyboard, Virtual *(also `craft_ui::rx::collection::selection::Pointer`)*
- **enum** `Slot` — variants Header, Item, Separator, Empty, Loader *(also `craft_ui::rx::collection::outline::Slot`)*
- **enum** `TreeMove` — variants Expand, Collapse, Focus *(also `craft_ui::rx::collection::tree::TreeMove`)*
- **function** `on_key` — (key, modifiers, c, state, options) *(also `craft_ui::rx::collection::keys::on_key`)*
- **function** `on_stop_key` — (key, modifiers, delegate, focused, typeahead, now, options) *(also `craft_ui::rx::collection::keys::on_stop_key`)*
- **struct** `GridDelegate` — methods (11) disabled, first_row, headers, last_row, mode, new, next_row, paging, prev_row, rtl, text · implements Delegate *(also `craft_ui::rx::collection::grid::GridDelegate`)*
- **struct** `GridOrder` — implements OrderOf *(also `craft_ui::rx::collection::grid::GridOrder`)*
- **struct** `ItemPress` — fields selects, acts, primary, secondary · methods (1) of *(also `craft_ui::rx::collection::keys::ItemPress`)*
- **struct** `KeyOptions` — fields wrap, escape, select_on_focus, no_select_all, typeahead, from_field, rtl, mac · methods (2) for_logic, stops *(also `craft_ui::rx::collection::keys::KeyOptions`)*
- **struct** `KeyState` — fields focused, logic, selected, typeahead, now *(also `craft_ui::rx::collection::keys::KeyState`)*
- **struct** `Keyed` — fields delegate, order, selectable, actionable *(also `craft_ui::rx::collection::keys::Keyed`)*
- **struct** `LinearDelegate` — methods (7) along_only, is_empty, len, new, orientation, rtl, text · implements Delegate *(also `craft_ui::rx::collection::delegate::LinearDelegate`)*
- **struct** `ListDelegate` — methods (9) disabled, lines, new, next, orientation, paging, prev, rtl, text · implements Delegate *(also `craft_ui::rx::collection::delegate::ListDelegate`)*
- **struct** `Operations` — constants ALL, COPY, LINK, MOVE, NONE · methods (4) allows, and, first, of *(also `craft_ui::rx::collection::dnd::Operations`)*
- **struct** `Outcome` — fields handled, focus, action *(also `craft_ui::rx::collection::keys::Outcome`)*
- **struct** `Outline` — methods (31) contains, first, follow, follow_selection, group_len, group_of, groups, header_place, insert, is_empty, key_at, keys_at, last, len, new, next, place, prev, rebuild, remove, set, set_loading, slot_at, slot_len, slot_place, slots_at, splices, stamp, with_empty, with_headers, with_separators · implements Flow, OrderOf *(also `craft_ui::rx::collection::outline::Outline`)*
- **struct** `Pages` — methods (10) cancel, fail, generation, has_more, is_loading, land, more, new, phase, start *(also `craft_ui::rx::collection::load::Pages`)*
- **struct** `Press` — fields by, shift, toggle · methods (1) by *(also `craft_ui::rx::collection::selection::Press`)*
- **struct** `SelectionLogic` — fields mode, behavior, disabled_behavior, disallow_empty, anchor, current · methods (13) clear, extend, is_disabled, is_select_all, is_selected, new, press, replace, select, select_all, set_keys, toggle, toggle_all *(also `craft_ui::rx::collection::selection::SelectionLogic`)*
- **struct** `Ticket` — fields generation, cursor · methods (1) is_more *(also `craft_ui::rx::collection::load::Ticket`)*
- **struct** `TreeDelegate` — methods (6) arrow, disabled, expand_all, new, paging, text · implements Delegate *(also `craft_ui::rx::collection::tree::TreeDelegate`)*
- **struct** `TreeOutline` — methods (28) ancestors, children, collapse, contains, expand, expanded, first, is_empty, is_expanded, is_folder, is_shown, key_at, keys, keys_at, last, len, level, new, next, parent, place, position, prev, rebuild, set_expanded, siblings, splices, stamp · implements Flow, OrderOf *(also `craft_ui::rx::collection::tree::TreeOutline`)*
- **struct** `Typeahead` — methods (4) is_active, new, search, type_char *(also `craft_ui::rx::collection::typeahead::Typeahead`)*
- **trait** `Delegate` — items (14) below, above, sideways, upright, left, right, first, last, home, end, selects_as, page_below, page_above, for_search *(also `craft_ui::rx::collection::delegate::Delegate`)*
- **trait** `Extents` — items (3) extent, viewport, content *(also `craft_ui::rx::collection::delegate::Extents`)*
- **trait** `Flow` — items (10) first, last, next, prev, all_keys, focus_after_insert, depth, parent, same_section, page *(also `craft_ui::rx::collection::dnd::Flow`)*
- **trait** `OrderOf` — items (4) place, keys_at, len, keys_for_all *(also `craft_ui::rx::collection::selection::OrderOf`)*

### `craft_ui::rx::collection::dnd`

- **constant** `OPEN_AFTER_MS`
- **function** `auto_scroll` — (at, start, end)
- **function** `choose_operation` — (allowed, modifiers, mac, preferred)
- **function** `default_target` — (flow, focused, selected, valid)
- **function** `drop_key` — (flow, current, key, modifiers, orientation, rtl, valid)
- **function** `label` — (flow, target)
- **function** `modifier_operation` — (modifiers, mac)
- **function** `next_valid` — (flow, from, forward, valid, wrap)
- **function** `page` — (flow, from, down, valid)
- **function** `reorder` — (order, moving, target)
- **function** `step` — (flow, from, forward)
- **function** `target_at` — (rows, at, valid)
- **struct** `Flat` — implements Flow
- **struct** `Paged` — implements Flow

### `craft_ui::rx::collection::typeahead`

- **constant** `WAIT_MS`

### `craft_ui::rx::components`

- **enum** `Activation` — variants Automatic, Manual
- **enum** `AutoFocus` — variants Selected, First, Last
- **enum** `Binding` — variants Own, Place, Split, Heard · methods (3) on_change, own, split · implements IntoBinding *(also `craft_ui::prelude::Binding`)*
- **enum** `BreadcrumbSeparator` — variants Chevron, Slash, Arrow, Dot
- **enum** `CalendarDuration` — variants Month, Days, Weeks
- **enum** `CalendarSelectionAlignment` — variants Start, Center, End
- **enum** `CalendarView` — variants Day, Month, Year · implements IntoBinding
- **enum** `ChartScale` — variants Linear, Fit, SymLog
- **enum** `ColorChannel` — variants Hue, Saturation, HsvSaturation, Brightness, Lightness, Opacity, Red, Green, Blue
- **enum** `ColorNameMessage` — variants Palette, Black, White, Gray, Pink, PinkRed, Red, RedOrange, Brown, BrownYellow, Orange, OrangeYellow, Yellow, YellowGreen, Green, GreenCyan, Cyan, CyanBlue, Blue, BluePurple, Purple, PurpleMagenta, Magenta, MagentaPink, VeryDark, Dark, Light, VeryLight, Pale, Grayish, Vibrant, Name, Transparent · constants NAMESPACE · methods (2) as_exhaustive, into_exhaustive · implements From, Message, MessageArg, Strings
- **enum** `ColumnPin` — variants Start, Free, End
- **enum** `DockAxis` — variants Horizontal, Vertical
- **enum** `ExportError` — variants NoFields, Incomplete
- **enum** `ExportPolicy` — variants Loaded, Require
- **enum** `FileError` — variants Cancelled, Unavailable, Rejected, Multiple, Read, Transfer
- **enum** `Focus` — variants Roving, Virtual
- **enum** `GridPasteError` — variants Limit, Shape, Target, Denied, Invalid
- **enum** `HourCycle` — variants H12, H24
- **enum** `LivePriority` — variants Polite, Assertive
- **enum** `Marks` — variants Selection, Checks
- **enum** `Period` — variants Week, Month, Quarter, Year · methods (3) bounds, containing, empty
- **enum** `PreviewImage` — variants Loading, Ready, Failed
- **enum** `ProgressVariant` — variants Default, Success, Warning, Danger
- **enum** `Prop` — variants Const, Rule · implements IntoFlag
- **enum** `ResizablePart` — variants Grip, Rule
- **enum** `RichMark` — variants Bold, Italic, Underline, Strike, Code, Link
- **enum** `ScrollbarShow` — variants Scrolling, Always
- **enum** `Segment` — variants Text, Token · methods (3) as_str, text, token
- **enum** `SidebarEdge` — variants Left, Right
- **enum** `SidebarPart` — variants Header, Footer, Item, Grip, Scrim
- **enum** `SortOrder` — variants Ascending, Descending
- **enum** `SpinnerFrame` — variants Text, Dots
- **enum** `SpinnerVariant` — variants Arc, Dots, Braille, BrailleCounter, Ellipsis · methods (2) frame_period, frames
- **enum** `TimePrecision` — variants Minute, Second
- **enum** `ToastPosition` — variants TopLeft, TopCenter, TopRight, BottomLeft, BottomCenter, BottomRight
- **enum** `Unmatched` — variants Revert, Keep, Create
- **enum** `UploadState` — variants Idle, Running, Cancelled, Failed, Complete
- **function** `bottom_links` — (label, safe_bottom, links)
- **function** `bottom_navigation` — (label, safe_bottom)
- **function** `bottom_tabs` — (label, safe_bottom, tabs)
- **function** `braille` — (byte)
- **function** `color_name` — (color)
- **function** `hex_code` — (color)
- **function** `highlighted` — (language, text)
- **function** `line_column` — (text, caret)
- **function** `selectable_text` — (content)
- **function** `skeleton` — ()
- **function** `spinner` — ()
- **function** `toaster` — (toasts)
- **function** `toaster_at` — (toasts, position)
- **function** `tour` — (cx, open, steps, labels)
- **function** `virtual_tiles` — (cx, label, layout, offset, build)
- **function** `with_tooltip` — (element, tip)
- **struct** `Accordion` — methods (6) bordered, disabled, disabled_section, multiple, new, section · implements Accessible, Changes, Component, Styled
- **struct** `Alert` — methods (6) dismissible, icon, new, no_icon, on_dismiss, title · implements CapabilityTarget, Component, Styled
- **struct** `AlertDialog` — methods (12) cancel_text, content_element, danger, described_by, entrance, keyboard, new, no_cancel, ok_text, on_cancel, on_ok, title · implements Accessible, Changes, Component, Control, Described, Styled
- **struct** `AppShell` — methods (14) bounds, compact, content, dark, flash_updates_with, footer, header, inspector, locale, new, sidebar, theme, theme_with, toaster · implements Component, Control, Styled
- **struct** `AspectRatio` — methods (8) child, contain, new, portrait, square, standard, ultrawide, video · implements Accessible, Component, Styled
- **struct** `Avatar` — methods (4) image, name, new, with_size · implements Accessible, Component, Styled
- **struct** `Badge` — methods (7) child, color, count, dot, icon, max, new · implements Accessible, Component, Styled
- **struct** `Breadcrumb` — methods (7) current, current_with, disabled_step, icon_step, new, separator, step · implements CapabilityTarget, Component, Labeled, Styled
- **struct** `Button` — methods (34) action, auto_focus, blank, cancel_press_on_exit, compact, current, custom, danger, dropdown_caret, ghost, icon, icon_only, keeps_focus, label_with, loading, loading_by, long_press_description, long_press_threshold, new, node_ref, of, on_click, on_click_event, on_long_press, outline, part, pressed, primary, selected, submit, tooltip, tooltip_with, with_size, with_variant · implements CapabilityTarget, Component, Control, Disable, Focusable, HasLeading, HasTrailing, Labeled, Pressable, Sizes, Styled
- **struct** `ButtonGroup` — methods (10) child, compact, ghost, new, option, outline, primary, selected, selected_all, vertical · implements Accessible, Component, Control, Disable, Labeled, ReportsChanges, Sizes, Styled
- **struct** `Calendar` — methods (26) calendar_system, described_by_ref, details_ref, disabled, disabled_dates, error, first_day_of_week, labelled_by_ref, max_date, min_date, month, new, now_with, on_month_change, on_select, selection_alignment, time_zone, time_zone_with, today, unavailable_range_end, view, visible_duration, visible_duration_with, visible_month, visible_months, years · implements CapabilityTarget, Changes, Component, Control, Described, Labeled, Styled
- **struct** `Card` — methods (6) child, description, footer, header, new, title · implements CapabilityTarget, Component, Styled
- **struct** `Carousel` — methods (6) looping, new, on_change, slide, slides, vertical · implements CapabilityTarget, Changes, Component, Control, Focusable, Labeled, Styled
- **struct** `Chart` — methods (21) area, areas, bar, bar_radius, bars, candlestick, color, data_table, inner_radius, line, lines, pie, pies, radar, radars, scale, series, series_label, stacked, ticks, window · implements CapabilityTarget, Changes, Component, Control, Labeled, Styled
- **struct** `ChartWindow` — methods (8) all, new, pan, select, selected, visible, zoom, zoom_to_selection · implements IntoBinding
- **struct** `Checkbox` — methods (9) accessibility_label, accessibility_label_with, indeterminate, invalid, label_with, new, read_only, required, validation · implements CapabilityTarget, Changes, Component, Control, Described, Disable, Focusable, Labeled, Pressable, Sizes, Styled
- **struct** `CodeEditor` — methods (12) anchor, auto_indent, caret, fill_pane, language, new, read_only, read_only_with, replacements, rows, scroll_row, visible_rows · implements CapabilityTarget, Changes, Component, Control, Focusable, Labeled, Scrollable, Styled
- **struct** `Collapsible` — methods (10) beside, content, content_element, disabled, new, panel_label, show_indicator, trigger, trigger_id, trigger_label · implements Accessible, Changes, Component, Styled
- **struct** `ColorArea` — methods (1) new · implements CapabilityTarget, Changes, Component, Control, Disable, Labeled, Styled
- **struct** `ColorField` — methods (5) channel, invalid, new, read_only_with, required · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Styled
- **struct** `ColorNamesGerman` — implements Strings, Translation
- **struct** `ColorPicker` — methods (4) new, on_change, open, palette · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Pressable, Styled
- **struct** `ColorSlider` — methods (2) new, orientation · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Styled
- **struct** `ColorSwatch` — methods (3) color_name, labelled_by_ref, new · implements CapabilityTarget, Component, Control, Labeled, Styled
- **struct** `ColorSwatchPicker` — methods (2) labelled_by_ref, new · implements CapabilityTarget, Changes, Component, Control, Labeled, Scrollable, Styled
- **struct** `ColorWheel` — methods (1) new · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Styled
- **struct** `Column` — methods (13) align, arrows_from_controls, flex, focus_children, key, row_header, sort_by, sort_by_key, sortable, span_columns, width, width_range, wrap
- **struct** `ColumnLayout` — methods (11) decode, encode, ids, move_to, new, pin, pinned, resize, set_visible, visible, width
- **struct** `Columns` — methods (6) cell, editable, field, text, view, view_with_row
- **struct** `Combobox` — methods (26) accessibility_label, allows_empty, caption, disabled_items, filter, items, items_with, keep_unmatched_text, label_by, label_with, labeled, load, loading, new, on_create, on_item_action, open, placeholder, read_only, required, search, sections, selection, text, unmatched, virtualized · implements CapabilityTarget, Changes, Collection, Component, Control, Disable, Focusable, Searchable, Selectable, Sizes, Styled
- **struct** `Command` — methods (9) action, checked, disabled, icon, keywords, new, of, shortcut, subtitle
- **struct** `CommandPalette` — methods (5) action, commands, group, new, placeholder · implements Accessible, Changes, Component, Control, Labeled, Styled
- **struct** `ContextMenu` — methods (4) child, menu, new, open · implements Accessible, Changes, Component, Control, Styled
- **struct** `DateField` — methods (6) error, invalid, new, read_only_with, required, zoned · implements CapabilityTarget, Changes, Component, Control, Disable, Labeled, Styled
- **struct** `DatePicker` — methods (14) close_on_select, disabled_dates, editable, error, hour_cycle, invalid, month, new, open, placeholder, placeholder_time, required, time_precision, years · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Styled
- **struct** `DateRange` — fields start, end
- **struct** `DateTimeRange` — fields dates, start_time, end_time · implements DateValue, IntoBinding
- **struct** `DescriptionList` — methods (7) bordered, columns, item, label_width, new, separator, vertical · implements Accessible, Component, Styled
- **struct** `Dialog` — methods (22) backdrop_keeps_open, centered, close_button, content, content_element, described_by, entrance, focus_title, footer, footer_element, initial_focus, keyboard, new, not_closable, on_close_request, on_submit, restore_focus, restore_focus_to, restore_focus_with, should_close_on_outside_press, title, width · implements Accessible, Changes, Component, Control, Described, Labeled, Styled
- **struct** `Dock` — methods (3) new, panel, vertical · implements Accessible, Changes, Component, Control, DragPreview, HasParts, Styled
- **struct** `DockLayout` — methods (10) active_tabs, close, move_to, new, open, restore, save, select, split, tabs · implements IntoBinding
- **struct** `DropZone` — methods (5) accessibility_label, child, drop_operation, new, on_drop · implements CapabilityTarget, Component, Control, Disable, Focusable, Styled
- **struct** `DropdownMenu` — methods (6) isolate_accessibility, menu, new, open, tray, trigger · implements Accessible, Changes, Component, Control, Disable, Styled
- **struct** `EditSession` — fields draft, error, saving · methods (5) cancel, changed, new, original, validate
- **struct** `Editable` — methods (9) commit_on_tab, display_with, editing, new, on_cancel, on_commit, on_tab, save_with, validate · implements Accessible, Changes, Component, Control, Disable, Styled
- **struct** `Empty` — methods (4) action, media, new, title · implements Accessible, Component, Described, Styled
- **struct** `Field` — methods (7) beside, control, error, error_from, labelled, new, required · implements Accessible, Component, Control, Described, Styled
- **struct** `FieldLabel` — methods (1) control
- **struct** `Fieldset` — methods (7) child, description, error, new, read_only, required, validation · implements CapabilityTarget, Component, Control, Disable, Styled
- **struct** `FileHandle` — methods (7) from_bytes, from_path, mime, name, read, read_range, size
- **struct** `FileOptions` — fields multiple, accept · methods (4) accept, multiple, new, validate
- **struct** `FileTrigger` — methods (5) drop_zone, icon, new, options, primary · implements CapabilityTarget, Component, Control, Disable, Focusable, Pressable, Styled
- **struct** `Form` — methods (5) child, errors, new, on_submit, validation · implements Accessible, Component, Styled
- **struct** `GridEdit` — methods (3) display_with, new, validate
- **struct** `GridExport` — methods (3) csv, field, new
- **struct** `GridList` — methods (40) arrows_from_controls, auto_focus, auto_focus_root, behavior, checkboxes, child_focus, description, disabled, disabled_behavior, disallow_empty, drag_and_drop, empty, empty_view, escape, focused, grid_layout, items, label_by, labeled, loading, mac_keys, matching, mode, new, no_typeahead, on_action, on_load_more, orientation, page_size, row, row_href, rtl, search, sections, select_on_focus, select_on_press_up, selection, tab_keys, virtualized, wrap · implements CapabilityTarget, Collection, Component, Control, DragPreview, Focusable, Labeled, Scrollable, Searchable, Selectable, SelectionControl, Styled
- **struct** `GridPaste` — fields max_bytes, max_rows, max_columns · methods (1) apply
- **struct** `GroupBox` — methods (4) child, new, title, with_variant · implements CapabilityTarget, Component, Styled
- **struct** `Header` — methods (5) end, new, start, title, title_with · implements Accessible, Component, Control, HasLeading, HasTrailing, Styled
- **struct** `HoverCard` — methods (7) delay, disabled, label, labelled_by, new, open, placement · implements Accessible, Changes, Component, Styled
- **struct** `IconButton` — methods (1) new
- **struct** `IcuCalendarSystem` — methods (1) new · implements CalendarSystem
- **struct** `ImagePreview` — methods (4) image, image_with, index, new · implements Accessible, Changes, Component, Control, Styled
- **struct** `Kbd` — methods (2) combo, new · implements Accessible, Component, Sizes, Styled
- **struct** `Label` — methods (4) for_control, new, required, secondary · implements Accessible, Component, Disable, Styled
- **struct** `Link` — methods (5) current, disabled, href, new, on_click · implements CapabilityTarget, Component, Disable, Focusable, Pressable, Styled
- **struct** `List` — methods (17) checked, checked_items, disabled_items, follow_search, hint, icon, items, keywords, labeled, new, on_confirm, on_reorder, placeholder, query, searchable, sections, subtitle · implements CapabilityTarget, Changes, Component, Control, DragPreview, Focusable, Labeled, Scrollable, Styled
- **struct** `ListSection` — fields title, items · methods (2) new, titled
- **struct** `Listbox` — methods (53) auto_focus, autocomplete, behavior, checked, description, disabled, disabled_behavior, disallow_empty, drag_and_drop, empty, empty_view, escape, focus, focus_on_hover, focused, follow_search, grid_layout, highlight_first_match, items, label_by, labeled, labelled_by_ref, load, loading, mac_keys, marks, matching, mode, new, no_typeahead, on_action, on_drag_end, on_insert, on_item_drop, on_load_more, on_move, on_reorder, on_root_drop, option, option_href, option_label, orientation, page_size, placeholder, rtl, search, sections, select_on_focus, select_on_press_up, selection, separate_sections, virtualized, wrap · implements CapabilityTarget, Collection, Component, Control, DragPreview, Focusable, Labeled, Scrollable, Searchable, Selectable, SelectionControl, Styled
- **struct** `LiveAnnouncer` — methods (5) announce, clear, new, region, visible_region
- **struct** `MarkRange` — fields bytes, mark
- **struct** `Markdown` — methods (6) close_partial, images, new, on_link, selection, soft_break_as_hard_break · implements CapabilityTarget, Changes, Component, Control, Labeled, Styled
- **struct** `MentionOption` — fields label, token · methods (1) new
- **struct** `MentionQuery` — fields trigger, prefix, range · methods (1) at
- **struct** `Mentions` — methods (1) new
- **struct** `MenuBar` — methods (3) menu, new, open · implements CapabilityTarget, Changes, Component, Control, Styled
- **struct** `MenuItem` — methods (11) accessibility_label, action, close_on_select, destructive, disabled, href, icon, new, on_click, shortcut, shortcut_for
- **struct** `Meter` — methods (4) new, range, value_text, variant · implements CapabilityTarget, Component, Control, Labeled, Styled
- **struct** `NumberInput` — methods (14) error, format_value, format_value_text, fraction_digits, grouping, labelled_by_ref, new, number_affixes, percentage, placeholder, read_only_with, required, stepper, validate_step · implements CapabilityTarget, Component, Control, Disable, Focusable, Labeled, ReportsChanges, Styled
- **struct** `OptionRow` — fields cx, key · methods (1) states
- **struct** `OtpInput` — methods (4) length, masked, new, on_complete · implements CapabilityTarget, Changes, Component, Control, Focusable, Labeled, Styled
- **struct** `Pagination` — methods (3) compact, new, visible_pages · implements CapabilityTarget, Changes, Component, Control, Labeled, Styled
- **struct** `PartStyles` — methods (1) get
- **struct** `PeriodSelection` — methods (3) bounds, clear, period · implements DateValue, IntoBinding
- **struct** `Popover` — methods (15) content, content_element, dialog, dismiss_label, dismiss_labelled_by, isolate_accessibility, label, labelled_by_ref, new, offset, open, placement, restore_focus_with, should_close_on_outside_press, trigger · implements Accessible, Changes, Component, Control, Styled
- **struct** `PopupMenu` — methods (28) accessibility_label, action_item, action_of, auto_focus_search, check_item, close_on_select, contain_focus, dialog_item, disabled_item, disabled_submenu, empty, entry, is_empty, item, label, loading, min_width, named_section, new, radio_item, restore_focus_to, searchable, section, selection_mode, separator, subdialog, submenu, virtualized · implements Accessible, Component
- **struct** `Progress` — methods (5) fraction, new, range, value_text, variant · implements CapabilityTarget, Component, Control, Labeled, Styled
- **struct** `ProgressList` — methods (4) label, new, step_content, steps · implements CapabilityTarget, Component, Styled
- **struct** `ProgressListItemContent` — methods (4) label, labelled_by_ref, labelled_by_refs, new · implements Accessible, Component, Styled
- **struct** `Radio` — methods (5) accessibility_label, accessibility_label_with, bound, new, on_click · implements CapabilityTarget, Component, Control, Disable, Focusable, Labeled, Pressable, ReportsChanges, Sizes, Styled
- **struct** `RadioGroup` — methods (10) child, disabled_options, horizontal, invalid, new, option, option_with_description, read_only, required, vertical · implements CapabilityTarget, Changes, Component, Control, Described, Disable, Sizes, Styled
- **struct** `RangeSlider` — methods (9) label, label_thumbs_by_group, new, orientation, range, show_value, step, value_inputs, visible_thumb_labels · implements CapabilityTarget, Changes, Component, Control, Disable, Styled
- **struct** `Rating` — methods (4) color, hovered, max, new · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Styled
- **struct** `Resizable` — methods (5) horizontal, on_resize, panel, sizes, vertical · implements Accessible, Component, Control, HasParts, Labeled, ReportsChanges, Sizes, Styled
- **struct** `ResizablePanel` — methods (4) fixed, new, range, size · implements IntoPanel
- **struct** `ResizeHandle` — methods (5) drag_thickness, hit_width, hover_thickness, thickness, touch_target · implements ThemeExtension, ThemedComponent
- **struct** `RichDocument` — methods (8) contains, markdown, marks, plain, replace, styled, text, toggle · implements IntoBinding
- **struct** `RichEditor` — methods (10) bullets, document, field, new, paste, redo, select, selection, toggle, undo
- **struct** `RowState` — methods (5) drag_handle, is_disabled, is_focused, is_selected, key
- **struct** `Sankey` — methods (1) new · implements CapabilityTarget, Component, Control, Labeled, Styled
- **struct** `ScrollArea` — methods (5) both, horizontal, new, offset, show · implements CapabilityTarget, Changes, Component, Control, Focusable, Scrollable, Styled
- **struct** `Select` — methods (24) accessibility_label, accessibility_label_with, allows_empty, auto_focus, clearable, close_on_select, disabled_items, fallback, fallback_with, isolate_accessibility, items, items_with, label_by, label_with, labeled, new, node_ref, open, placeholder, query, required, searchable, select_on_press_up, style_part · implements CapabilityTarget, Changes, Collection, Component, Control, Disable, Focusable, Selectable, Sizes, Styled
- **struct** `SelectionBinding` — methods (1) new
- **struct** `Separator` — methods (4) dashed, decorative, horizontal, vertical · implements Accessible, Component, Control, Labeled, Styled
- **struct** `Settings` — methods (5) new, page, pages, query, selected · implements CapabilityTarget, Changes, Component, Control, Labeled, Scrollable, Styled
- **struct** `SettingsGroup` — methods (4) item, items, new, title
- **struct** `SettingsItem` — methods (3) description, keywords, new
- **struct** `SettingsPage` — methods (4) group, groups, icon, new
- **struct** `Sheet` — methods (14) backdrop_keeps_open, content, content_element, edge, footer, footer_element, initial_focus, new, on_close_request, on_submit, restore_focus_to, restore_focus_with, size, title · implements Accessible, Changes, Component, Control, Described, Styled
- **struct** `Sidebar` — methods (26) child, collapsed, edge, empty, footer, group, header, icon_by, items, new, on_dismiss, on_resize, on_select, overlay_below, rail, resizable, resize_label, right, scrim_id, search, search_by, selection, style_footer, style_grip, style_header, style_item · implements CapabilityTarget, Collection, Component, Control, Extend, Focusable, HasParts, Labeled, Scrollable, Searchable, Selectable, Styled, ThemedComponent
- **struct** `SidebarGroup` — methods (6) child, children, icon_by, items, new, untitled · implements Extend
- **struct** `SidebarItem` — methods (12) active, children, disabled, hidden_when, icon, keyword, leading, new, on_click, open, suffix, value · implements Changes, Control, Extend, HasLeading, HasTrailing
- **struct** `SidebarItems` — methods (4) label_by, render_item, search, selection
- **struct** `SidebarStyle` — fields width, rail_width, item_height, item_radius · methods (4) item_height, item_radius, rail_width, width · implements ThemeExtension
- **struct** `SidebarTrigger` — methods (2) edge, new · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Pressable, Styled
- **struct** `Slider` — methods (16) accessibility_label, format_value, labelled_by_ref, max, min, new, node_ref, on_change_end, orientation, percentage_value_input, range, show_value, step, thumb_disabled, value_input, visible_label · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, Labeled, Sizes, Styled
- **struct** `Spinner` — methods (3) new, paused, variant · implements Accessible, Component, Labeled, Styled
- **struct** `StatusBar` — methods (4) child, left, new, right · implements Accessible, Component, Control, HasLeading, HasTrailing, Styled
- **struct** `Step` — methods (3) disabled, icon, new · implements Described
- **struct** `Stepper` — methods (11) allows_selecting_incomplete_steps, completed, label, limit_navigation, navigation_buttons, new, panels, step, step_labelled_by_ref, steps, vertical · implements CapabilityTarget, Changes, Component, Control, Disable, Styled
- **struct** `Switch` — methods (7) accessibility_label, accessibility_label_with, invalid, label_with, new, read_only, required · implements CapabilityTarget, Changes, Component, Control, Described, Disable, Focusable, Labeled, Pressable, Sizes, Styled
- **struct** `TabBar` — methods (18) activation, disabled_tab, icon_tab, link_tab, named_panel, new, no_wrap, panel, pill, prefix, segmented, suffix, tab, tab_id, tab_tooltip, vertical, with_variant, wrap · implements CapabilityTarget, Changes, Component, Control, Disable, HasLeading, HasTrailing, Sizes, Styled
- **struct** `Table` — methods (43) actions_only, behavior, body, checked, checked_one, column, column_layout, disabled, disabled_behavior, disallow_empty, drag_and_drop, empty, escape, focus_mode, footer, loading, mac_keys, new, no_typeahead, on_activate, on_drag_end, on_insert, on_item_drop, on_load_more, on_move, on_reorder, on_root_drop, on_row_click, on_width_change, page_size, row_href, row_label, rtl, search, search_by, search_text, select_on_long_press, select_on_press_up, selected, selection, sort, tab_keys, tree · implements CapabilityTarget, Collection, Component, Control, DragPreview, Focusable, Labeled, Scrollable, Searchable, Selectable, SelectionControl, Styled
- **struct** `TableCell` — fields cx, entry, row
- **struct** `TableRows` — methods (2) label, new · implements Styled
- **struct** `TableTree` — methods (4) default_expanded, expanded, new, on_expanded_change
- **struct** `Tag` — methods (10) danger, info, new, outline, primary, rounded_full, success, warning, with_size, with_variant · implements Accessible, Component, Styled
- **struct** `TagGroup` — methods (17) description, descriptions, details, disabled_tags, empty, error, label, labeled, links, new, on_action, on_remove, replace_selection, select_on_release, selection, tag_labels, tooltips · implements Accessible, Changes, Component, Control, Labeled, Styled
- **struct** `TextInput` — methods (35) accept, anchor, auto_focus, autocapitalize, autocorrect, caret, code, described_by_ref, enter_action, grows_to, highlight, highlight_with, input_kind, invalid, labelled_by, leave_up_down, multiline, new, new_password, node_ref, on_change, on_clear, on_submit, password, placeholder, prefix, read_only, read_only_with, required, revealed, search, select_all_on_tab, spellcheck, suffix, tab_types · implements CapabilityTarget, Changes, Component, Control, Described, Disable, Focusable, HasLeading, HasTrailing, Labeled, Scrollable, Sizes, Styled
- **struct** `Tile` — fields index, rect
- **struct** `TileGrid` — methods (1) new · implements VirtualLayout
- **struct** `Time` — fields hour, minute, second · methods (1) new
- **struct** `TimeField` — methods (6) error, hour_cycle, new, precision, read_only_with, required · implements CapabilityTarget, Changes, Component, Control, Disable, Labeled, Styled
- **struct** `TitleBar` — methods (2) child, new · implements Accessible, Component, Control, Styled
- **struct** `Toasts` — methods (9) clear, dismiss, dismiss_named, is_empty, len, new, push, with_limit, with_newest_first
- **struct** `Toggle` — methods (3) icon, new, outline · implements CapabilityTarget, Changes, Component, Control, Disable, Focusable, HasLeading, HasTrailing, Labeled, Pressable, Sizes, Styled
- **struct** `TokenField` — methods (8) mac_keys, mentions, multiline, new, placeholder, read_only_with, tokenize, with_input · implements CapabilityTarget, Changes, Component, Control, Described, Disable, Focusable, Labeled, Scrollable
- **struct** `Toolbar` — methods (5) child, new, no_wrap, roving_tab_stop, vertical · implements CapabilityTarget, Component, Control, Disable, Labeled, Styled
- **struct** `ToolbarGroup` — methods (2) child, new · implements CapabilityTarget, Component, Styled
- **struct** `Tooltip` — methods (4) close_delay, delay, new, on
- **struct** `TourLabels` — fields title, previous, next, finish
- **struct** `TourStep` — methods (2) bounds, new
- **struct** `TransferList` — methods (2) disabled_items, new · implements Accessible, Changes, Component, Control
- **struct** `TransferSide` — methods (1) new
- **struct** `Tree` — methods (45) arrows_from_controls, behavior, checkboxes, checkboxes_when, disabled, disabled_behavior, disabled_when, disallow_empty, drag_and_drop, drag_handles, empty, empty_view, escape, expanded, focus_children, indeterminate, loading, loading_rows, mac_keys, mode, navigation, new, no_typeahead, on_action, on_confirm, on_drag_end, on_expand, on_insert, on_item_drop, on_move, on_reorder, on_root_drop, page_size, row_controls, row_controls_with_navigation, row_href, rtl, rtl_when, sectioned, select_on_focus, select_on_press_up, selection, tab_keys, virtualized, wrap · implements CapabilityTarget, Collection, Component, Control, DragPreview, Focusable, Labeled, Scrollable, Selectable, SelectionControl
- **struct** `TreeItem` — fields key, label, children, expanded, disabled, icon, detail, lazy, name, link · methods (12) child, children, detail, disabled, expanded, icon, icon_colored, is_folder, lazy, link, name, new
- **struct** `TreeNavigationState` — methods (3) is_current, is_current_ancestor, key
- **struct** `TreeSection` — methods (2) named, titled
- **struct** `TreeSelect` — methods (2) multiple, new · implements CapabilityTarget, Component, Control, Disable, Focusable, Pressable, ReportsChanges
- **struct** `Typography` — methods (16) accent, blockquote, bold, code, danger, h1, h2, h3, h4, lead, muted, new, paragraph, small, tone, truncate · implements Accessible, Component, Styled
- **struct** `Upload` — methods (7) cancel, current, new, percent, retry, start, state
- **struct** `UploadChunk` — fields file, index, offset, bytes · methods (1) is_last
- **struct** `Waterfall` — methods (1) new · implements VirtualLayout
- **trait** `Bind` — items (1) bound
- **trait** `CalendarSystem` — items (8) first_of_month, first_of_year, year, months_in_year, add_months, add_years, format_part, format_date
- **trait** `Changes` — items (4) Value, value_slot, with_value, on_change *(also `craft_ui::prelude::Changes`)*
- **trait** `Choice` — items (7) Item, MANY, has, pick, clear, chosen, retain
- **trait** `Collection` — items (1) Key *(also `craft_ui::prelude::Collection`)*
- **trait** `Control` — items (2) id_slot, id *(also `craft_ui::prelude::Control`)*
- **trait** `DateFieldValue` — items (2) civil_date, with_civil_date
- **trait** `DateValue` — items (14) MULTIPLE, HAS_TIME, pick, time_zone, pick_with_zone, selection_span, picked, between, complete, ready_to_submit, finish_times, anchor, pending_start, written
- **trait** `Decorated` *(also `craft_ui::prelude::Decorated`)*
- **trait** `Described` — items (2) description_slot, description *(also `craft_ui::prelude::Described`)*
- **trait** `Disable` — items (4) disabled_slot, disabled, disabled_by, requires *(also `craft_ui::prelude::Disable`)*
- **trait** `HasLeading` — items (1) leading *(also `craft_ui::prelude::HasLeading`)*
- **trait** `HasParts` — items (3) Part, parts_mut, part *(also `craft_ui::prelude::HasParts`)*
- **trait** `HasTrailing` — items (1) trailing *(also `craft_ui::prelude::HasTrailing`)*
- **trait** `IntoBinding` — items (2) into_binding, observed *(also `craft_ui::prelude::IntoBinding`)*
- **trait** `IntoFlag` — items (1) into_flag
- **trait** `IntoPanel` — items (1) into_panel
- **trait** `Labeled` — items (2) label_slot, label *(also `craft_ui::prelude::Labeled`)*
- **trait** `Navigable` *(also `craft_ui::prelude::Navigable`)*
- **trait** `Numeric` — items (2) to_f64, from_f64
- **trait** `Outcome` — items (1) verdict
- **trait** `ReadBinding` — items (4) read, project, or, and *(also `craft_ui::prelude::ReadBinding`)*
- **trait** `ReportsChanges` — items (3) Change, change_slot, on_change *(also `craft_ui::prelude::ReportsChanges`)*
- **trait** `Searchable` — items (1) search *(also `craft_ui::prelude::Searchable`)*
- **trait** `Selectable` — items (2) Selection, selection *(also `craft_ui::prelude::Selectable`)*
- **trait** `SelectionControl` — items (6) Key, selection_slot, selection, behavior, disabled_behavior, disallow_empty *(also `craft_ui::prelude::SelectionControl`)*
- **trait** `SelectionValue` — items (3) MODE, picked, from_picked
- **trait** `Sizes` — items (2) size_slot, with_size *(also `craft_ui::prelude::Sizes`)*
- **trait** `SplitParts` — items (2) style_grip, style_rule *(also `craft_ui::prelude::SplitParts`)*
- **trait** `ThemedComponent` — items (1) Style
- **trait** `ValueView` — items (3) Value, render, new *(also `craft_ui::prelude::ValueView`)*
- **trait** `VirtualLayout` — items (3) count, extent, visible
- **trait** `WriteBinding` — items (3) map_both, inverted, optional *(also `craft_ui::prelude::WriteBinding`)*
- **type_alias** `Bound` *(also `craft_ui::prelude::Bound`)*
- **type_alias** `FileDialog`
- **type_alias** `FileSelection`
- **type_alias** `Split`

### `craft_ui::rx::drag`

- **function** `dragging` — ()
- **struct** `DragAndDrop` — methods (21) accept_files, accept_text, allowed_operations, disabled_when, drag_items, draggable, drop_operation, item_droppable, new, on_drag_end, on_drag_start, on_insert, on_item_drop, on_move, on_reorder, on_root_drop, pointer_from_handle, preferred_operation, refuse_items, render_drag_preview, render_drop_indicator · implements DragPreview
- **struct** `DragEnd` — fields keys, operation, internal
- **struct** `DragItem` — methods (4) formats, get_text, text, with_text
- **struct** `DropItems` — fields keys, texts, data, files, handles
- **struct** `DropOffer` — fields operations, has_text, has_files, file_types
- **struct** `Insert` — fields items, target, operation
- **struct** `ItemDrop` — fields items, key, internal, operation
- **struct** `Move` — fields keys, target, operation
- **struct** `Reorder` — fields keys, target, operation · methods (1) apply
- **struct** `RootDrop` — fields items, internal, operation
- **struct** `RowStates` — methods (3) drag_handle, is_dragging, is_drop_target
- **type_alias** `PreviewContent`

### `craft_ui::rx::holes`

- **constant** `SHOWN_FROM_ROWS`
- **enum** `HoleKind` — variants Text, Style, Conditions, State, Input, Semantics
- **function** `check_fragments` — (on)
- **function** `fragments` — (text_sizes)
- **function** `record_holes` — (on)
- **function** `rows_shown_from` — (rows)
- **function** `take_holes` — ()
- **struct** `Hole` — fields site, kind, layout, paint
- **struct** `SiteHoles` — fields depth, kind, made_at, end, fixed_text, message
- **struct** `TemplateFragments` — fields rows, sites, row_fragments, fragments, hits, mismatches · methods (1) hit_rate
- **struct** `TemplateHoles` — fields sites, holes, unshareable, own_rows · methods (5) count, fixed_subtrees, layout_reads, reads, render

### `craft_ui::script`

- **constant** `SETTLE_MS`
- **enum** `Check` — variants Text, Shows, Hides, Focused, Unfocused, NoFocus, Contains, Selected, Checked, Expanded, Value, Aspect, Painted, Icons, Near, Aria, AriaTree, NoAria, Drawn, VisibleIn, EntirelyVisibleIn, SameOrigin, Position, Active, ActiveDescendant, Announced, Popup, Controls, LabelledBy, DescribedBy, Details, Href, Structure, State, Outline, Says, Flagged, Described, Caret, SearchKeyboard, Opened, OpenedExactly, Clipboard, Marked · methods (50) active, active_descendant, announced, aria, aria_tree, aspect, caret, checked, clipboard, contains, controls, described, described_by, details, drawn, entirely_visible_in, expanded, flagged, focused, hides, holds, hovered, href, icons, labelled_by, marked, near, never_says, no_aria, no_focus, opened, opened_exactly, outline, painted, popup, position, pressed, ring, same_origin, says, search_keyboard, selected, shows, structure, text, unfocused, unpainted, value, visible_in, within · implements Display
- **enum** `Side` — variants Top, Bottom, Left, Right, Middle
- **function** `facts` — (n)
- **struct** `Script` — fields name, suite, steps · methods (2) in_suite, new
- **struct** `Step` — fields input, say, checks, settle_ms · methods (5) check, new, see, settle_ms, target

### `craft_ui::strings`

- **enum** `KitMessage` — variants Close, Clear, MarkdownNote, MarkdownTip, MarkdownImportant, MarkdownWarning, MarkdownCaution, Commands, CommandSearch, Minimize, Maximize, Restore, CloseWindow, ResizeHandle, Calendar, CalendarGridName, TodayDate, PickDate, DateMonth, DateDay, DateYear, DateMonthPlaceholder, DateDayPlaceholder, DateYearPlaceholder, DateRequired, DateRangeRequired, StartDate, EndDate, StartTime, EndTime, OpenCalendar, ToggleSidebar, SelectAllRows, SelectRow, NoRows, Hour, Minute, Second, Period, Am, Pm, Formatted, PickColor, Hue, Saturation, Lightness, Opacity, Brightness, ColorRed, ColorGreen, ColorBlue, HexCode, ColorRequired, Carousel, CodeEditor, LineColumn, SelectedChars, SelectedLines, PlainText, Changes, OldLine, NewLine, DiffCode, BeforeText, AfterText, AddedLine, DeletedLine, MovedLine, ShowUnchanged, ChangeOf, ChangeCount, NoChanges, SlideOf, SortedAscending, SortedDescending, Chart, Ok, Cancel, Previous, Next, Steps, StepCompleted, StepCurrent, StepIncomplete, Notifications, Increase, Decrease, NumberField, NumberRangeError, Page, Pagination, Breadcrumb, Select, Search, NoMatches, ShowOptions, Cut, Copy, Paste, SelectAll, TextActions, SelectionStart, SelectionEnd, Loading, Progress, Meter, Required, ChooseAnOption, SearchRequired, Dismiss, Icon, Initials, EscapeKey, SpaceKey, HomeKey, EndKey, PageUpKey, PageDownKey, MenuKey, ControlKey, AltKey, ShiftKey, SuperKey, EnterKey, TabKey, BackspaceKey, DeleteKey, RatingOf, OneTimeCode, DragStarted, DropComplete, DropCanceled, DropOnCollection, DropOn, ExpandRow, CollapseRow, Expand, Collapse, InsertBefore, InsertBetween, InsertAfter, DropIndicator, LongPressPreview, DragHint, DragHintAlt, DropHint, DragTouchHint, DragLongPress, DragLongPressMany, DragCancelHint, DragCancelTouchHint, DropClickHint, DropTouchHint, DragStartedAccessible, DragStartedTouch, DraggedItems, DragSelectedItems, LoadingMore, ClearSearch, RemoveTag, RemoveHint, NoTags, NoOptions, FillIn, Removed · constants NAMESPACE · methods (2) as_exhaustive, into_exhaustive · implements From, Message, MessageArg, Strings *(also `craft_ui::prelude::KitMessage`)*
- **enum** `Locale` — variants Translated, Identity, Pseudo, PseudoRtl · constants ALL · methods (3) as_exhaustive, dir, into_exhaustive
- **enum** `MessagePart` — variants Tooltip, Label, Description, Placeholder, AccessKey · constants ALL · methods (1) name
- **function** `check_catalog` — (tag, source)
- **function** `clear_untranslated` — ()
- **function** `identity_key` — (text)
- **function** `isolate` — (value)
- **function** `locale` — ()
- **function** `part` — (message, part)
- **function** `pseudo` — (english)
- **function** `right_to_left` — (language)
- **function** `stale` — (strings)
- **function** `text` — (message)
- **function** `untranslated` — ()
- **function** `validate_section` — (section, namespace, tag, first_line)
- **struct** `Arg` — fields text, quantity, name, case · methods (3) named, of, term
- **struct** `Catalog` — fields problems · methods (5) embedded, entry, load, load_migrating, version · implements Strings
- **struct** `English` — implements Strings
- **struct** `KitGerman` — implements Strings, Translation
- **struct** `Locales` — methods (5) fallback_chain, fallback_font, include, new, provide *(also `craft_ui::prelude::Locales`)*
- **struct** `Namespace` — fields name, messages
- **struct** `Schema` — fields name, arity, names, english, stamp, attributes, parts · methods (2) line, note
- **struct** `Untranslated` — fields language · methods (2) is, type_name
- **trait** `MessageArg` — items (5) english, quantity, case, encode, decode
- **trait** `Strings` — items (5) text, part, has, stamps, language *(also `craft_ui::prelude::Strings`)*
- **trait** `Translation` — items (2) Message, LANGUAGE
- **type_alias** `SharedStrings`

### `craft_ui::strings::lock`

- **function** `check` — (path)
- **function** `stamp_file` — (path, enum_name, reviewed)
- **function** `text` — ()

### `craft_ui::strings::xliff`

- **function** `export` — (translated, language)
- **function** `import` — (xliff, version)

### `craft_ui::style`

- **enum** `Align` — variants Stretch, Start, Center, End · constants ALL · methods (2) as_exhaustive, into_exhaustive *(also `craft_ui::prelude::Align`)*
- **enum** `AreaError` — variants NotRectangle, TooLarge · implements Display *(also `craft_ui::prelude::AreaError`)*
- **enum** `Background` — variants Solid, Linear, Radial, Conic · methods (2) as_exhaustive, into_exhaustive
- **enum** `BaseColor` — variants Fixed, Token · methods (2) as_exhaustive, into_exhaustive
- **enum** `BorderStyle` — variants Solid, Dashed *(also `craft_ui::prelude::BorderStyle`)*
- **enum** `Color` — variants Fixed, Token, Derived · methods (6) as_exhaustive, base, into_exhaustive, mix, opacity, resolve · implements From *(also `craft_ui::prelude::Color`)*
- **enum** `Cursor` — variants Default, Pointer, Text, Move, NotAllowed, Grab, ColResize, RowResize *(also `craft_ui::prelude::Cursor`)*
- **enum** `Decoration` — variants None, Underline, LineThrough · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `Derived` — variants Mix, Contrast
- **enum** `Dir` — variants Ltr, Rtl, Auto · constants ALL · methods (2) as_exhaustive, into_exhaustive *(also `craft_ui::prelude::Dir`)*
- **enum** `Direction` — variants Row, Column · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `Display` — variants Block, Flex, Grid, Overlay, Hidden · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `Fill` — variants Color, Linear, Radial, Conic · methods (2) as_exhaustive, into_exhaustive · implements From *(also `craft_ui::prelude::Fill`)*
- **enum** `FontChoice` — variants Token, Stack · methods (2) as_exhaustive, into_exhaustive
- **enum** `FontStyle` — variants Normal, Italic *(also `craft_ui::prelude::FontStyle`)*
- **enum** `Inset` — variants Px, Frac · methods (2) as_exhaustive, into_exhaustive
- **enum** `InsetValue` — variants Auto, Px, Frac · implements From
- **enum** `Justify` — variants Start, End, Center, Between, Around, Evenly · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `Length` — variants Auto, Px, MainPx, Frac, Screen, Fit, Fill, MinContent · methods (2) as_exhaustive, into_exhaustive · implements From *(also `craft_ui::prelude::Length`)*
- **enum** `LineHeight` — variants Relative, Px · methods (2) as_exhaustive, into_exhaustive · implements From
- **enum** `MarginValue` — variants Px, Auto · methods (2) as_exhaustive, into_exhaustive · implements From
- **enum** `Position` — variants Static, Relative, Absolute · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `Radius` — variants Px, Theme, Concentric · implements From *(also `craft_ui::prelude::Radius`)*
- **enum** `ReadingOrder` — variants Source, Visual *(also `craft_ui::prelude::ReadingOrder`)*
- **enum** `RuleExtent` — variants Segmented, Full *(also `craft_ui::prelude::RuleExtent`)*
- **enum** `Shrink` — variants None, Equal, Proportional *(also `craft_ui::prelude::Shrink`)*
- **enum** `Spacing` — variants Px, Token · implements From
- **enum** `TextAlign` — variants Left, Center, Right · constants ALL · methods (2) as_exhaustive, into_exhaustive *(also `craft_ui::prelude::TextAlign`)*
- **enum** `TextOverflow` — variants Clip, Ellipsis, EllipsisMiddle *(also `craft_ui::prelude::TextOverflow`)*
- **enum** `Transform` — variants None, Upper, Lower, Capitalize · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **enum** `Visibility` — variants Visible, Hidden *(also `craft_ui::prelude::Visibility`)*
- **enum** `WhiteSpace` — variants Normal, NoWrap *(also `craft_ui::prelude::WhiteSpace`)*
- **function** `conic_gradient` — (stops) *(also `craft_ui::prelude::conic_gradient`)*
- **function** `contrast_color` — (background)
- **function** `layout_defaults` — () *(also `craft_ui::prelude::layout_defaults`)*
- **function** `linear_gradient` — (angle, from, to) *(also `craft_ui::prelude::linear_gradient`)*
- **function** `lookup` — (family, shade)
- **function** `oklch` — (l, c, h)
- **function** `px` — (value) *(also `craft_ui::prelude::px`)*
- **function** `radial_gradient` — (from, to) *(also `craft_ui::prelude::radial_gradient`)*
- **function** `relative` — (fraction) *(also `craft_ui::prelude::relative`)*
- **function** `rgb` — (hex) *(also `craft_ui::prelude::rgb`)*
- **function** `space` — (n) *(also `craft_ui::prelude::space`)*
- **function** `try_tw` — (family, shade)
- **function** `tw` — (family, shade) *(also `craft_ui::prelude::tw`)*
- **struct** `AreaRect` — fields col, row, cols, rows *(also `craft_ui::prelude::AreaRect`)*
- **struct** `Axes` — constants BOTH, X, Y · methods (1) contains · implements BitOr *(also `craft_ui::prelude::Axes`)*
- **struct** `Corners` — constants ALL, BOTTOM, BOTTOM_LEFT, BOTTOM_RIGHT, LEFT, RIGHT, TOP, TOP_LEFT, TOP_RIGHT · methods (1) contains · implements BitOr *(also `craft_ui::prelude::Corners`)*
- **struct** `DerivedColor` — methods (1) get
- **struct** `FontWeight` — constants BLACK, BOLD, EXTRA_BOLD, EXTRA_LIGHT, LIGHT, MEDIUM, NORMAL, SEMIBOLD, THIN *(also `craft_ui::prelude::FontWeight`)*
- **struct** `GapRule` — fields width, color, inset, extent · methods (4) color, full, inset, new *(also `craft_ui::prelude::GapRule`)*
- **struct** `GridAreas` — methods (4) columns, get, new, with_gaps *(also `craft_ui::prelude::GridAreas`)*
- **struct** `GridPlace` — fields col_start, row_start, row_span
- **struct** `Hsla` — fields h, s, l, a · implements From, IntoBinding
- **struct** `LayoutDefaults` — fields row_items, row_items_keep_content, column_items, stretch_in_fitted_parent, min_content_inherits, scroll_containers_shrink, dir, dir_auto · constants CRAFT, NONE · implements From *(also `craft_ui::prelude::LayoutDefaults`)*
- **struct** `LayoutEdit` — fields row_items, row_items_keep_content, column_items, stretch_in_fitted_parent, min_content_inherits, scroll_containers_shrink, dir, dir_auto, inherit, offers · methods (12) apply, column_items, dir, inherit, min_content_inherits, new, offers, row_items, row_items_keep_content, scroll_containers_shrink, stretch_in_fitted_parent, then · implements From *(also `craft_ui::prelude::LayoutEdit`)*
- **struct** `Oklab` — fields l, a, b
- **struct** `Oklch` — fields l, c, h, a · methods (1) to_rgba
- **struct** `Px` — implements From, Neg *(also `craft_ui::prelude::Px`)*
- **struct** `Relative` — implements From *(also `craft_ui::prelude::Relative`)*
- **struct** `ResolvedRule` — fields width, color, inset, extent
- **struct** `ResolvedText` — fields size, line_height, weight, color, align, italic, decoration, transform, tracking, no_wrap, ellipsis, line_clamp, wrap, middle, fit, font, features, stretch
- **struct** `Rgba` — fields r, g, b, a · constants BLACK, TRANSPARENT, WHITE · methods (9) contrast_ratio, hex, luminance, mix, over, parse_hex, to_oklab, to_oklch, with_alpha · implements From, IntoBinding *(also `craft_ui::prelude::Rgba`)*
- **struct** `ScopeRules`
- **struct** `Shadow` — fields x, y, blur, spread, color, inset · methods (1) drop
- **struct** `Sides` — constants ALL, BOTTOM, LEFT, RIGHT, TOP, X, Y · methods (1) contains · implements BitOr *(also `craft_ui::prelude::Sides`)*
- **struct** `Style` — fields display, direction, reverse, wrap, grid_columns, grid_rows, col_span, grid_place, grid_areas, lanes, subgrid_rows, wrap_lines, position, inset, center_anchor, width, height, min_w, min_h, max_w, max_h, aspect, padding, margin, gap, justify, items, align_x, align_y, self_align, grow, order, reading_order, gap_rules, layout, layout_edit, layout_for_children, shrink, basis, z, bg, tint, border, border_color, dashed, radius, corners, concentric, shadows, transform, layout_linear, layout_fit, containment, contour_spacing, sticky, outline, outline_offset, outline_color, outline_dashed, opacity, clip, text, cursor_pointer, pointer_events, hit_slop, visible
- **struct** `StyleRefinement` — fields display, direction, wrap, col_span, position, inset, center_anchor, width, height, min_w, min_h, max_w, max_h, aspect, padding, margin, gap, justify, items, align_x, align_y, self_align, grow, z, bg, border, border_color, rare, dashed, radius, outline, outline_offset, outline_color, outline_dashed, opacity, clip, text_size, leading, weight, text_color, text_align, italic, decoration, transform, tracking, no_wrap, ellipsis, cursor_pointer, pointer_events, visible · methods (2) is_empty, refine · implements ContainerStyle, GridStyle, SequenceStyle, Styled *(also `craft_ui::prelude::StyleRefinement`)*
- **struct** `TextStyle` — fields size, line_height, weight, color, align, italic, decoration, transform, tracking, no_wrap, ellipsis, line_clamp, wrap, middle, fit, font, features, stretch · methods (1) inherit
- **struct** `Transform2` — fields translate, scale, origin, rotate
- **struct** `WrapLines` — fields balance, last_line · constants DEFAULT
- **trait** `Aligns` — items (1) align *(also `craft_ui::prelude::Aligns`)*
- **trait** `ContainerStyle` — items (4) column_rules, row_rules, gap, align_items *(also `craft_ui::prelude::ContainerStyle`)*
- **trait** `GridStyle` — items (5) grid_cols, grid_rows, grid_areas, lanes, subgrid_rows *(also `craft_ui::prelude::GridStyle`)*
- **trait** `Grows` — items (3) grow, flex_basis, shrink *(also `craft_ui::prelude::Grows`)*
- **trait** `Insets` — items (2) inset, center_anchor *(also `craft_ui::prelude::Insets`)*
- **trait** `ItemOps` *(also `craft_ui::prelude::ItemOps`)*
- **trait** `Margins` — items (1) margin *(also `craft_ui::prelude::Margins`)*
- **trait** `Orders` — items (1) order *(also `craft_ui::prelude::Orders`)*
- **trait** `SequenceStyle` — items (8) axis, wrap_last_line, align_x, align_y, direction, wrap_children, justify_content, contour_gaps *(also `craft_ui::prelude::SequenceStyle`)*
- **trait** `Spans` — items (6) span, col_span, row_span, col_start, row_start, grid_cell *(also `craft_ui::prelude::Spans`)*
- **trait** `Styled` — items (100) style_mut, style, when, hover, focused, focus_visible, dragging, when_pressed, when_selected, when_disabled, when_checked, transition, transition_all, below, mobile, tablet, desktop, mobile_only, aspect_ratio, with_layout_edits, dir, with_child_layout_edits, reading_order, bg, text_color, tint, opacity, z_order, visually_hidden, visually_hidden_until_focus, hit_slop, font_weight, font_family, font, font_feature, font_stretch, line_clamp, translate, translate_x, translate_y, visual_scale, visual_scale_x, visual_scale_y, visual_rotate, layout_rotate, layout_scale, layout_scale_x, layout_scale_y, layout_skew, corner_shape, layout_fit, layout_transform, sticky_top, sticky_right, sticky_bottom, sticky_left, transform_origin, shadows, outline_color, outline_offset, display, visibility, size, fill, fit_content, fill_remaining, weight, fixed, constrain, center, width, height, min_width, max_width, min_height, max_height, min_size, max_size, padding, border, border_color, border_style, radius, clip, cursor, pointer_events, containment, font_size, line_height, font_style, text_decoration, text_transform, letter_spacing, text_align, text_wrap_style, white_space, text_overflow, fit_text, outline_width, outline_style *(also `craft_ui::prelude::Styled`)*

### `craft_ui::tasks`

- **function** `now` — ()
- **function** `sleep` — (ms)

### `craft_ui::testing`

- **enum** `Appearance` — variants Light, Dark
- **enum** `Contract` — variants Accessible, Focusable, Pressable, Disabled, Selectable, Scrollable, Resizable, Submittable
- **enum** `Device` — variants Phone, Tablet, Desktop · methods (1) size
- **struct** `BindingUpdate` — fields element, property, runs, sources
- **struct** `Control` — methods (8) click, expect_focused, expect_state, expect_text, expect_value, focus, press, type_text
- **struct** `SidebarProbe` — methods (3) expect_collapsed, expect_width, resize_to
- **struct** `TestApp` — fields device, appearance, locale · methods (27) advance, button, check, checkbox, combobox, control, expect_accessible, expect_message, expect_no_message, expect_no_overflow, expect_no_sideways_overflow, expect_no_text_overlap, expect_submits, expect_valid_frames, get, harness, mount, new, radio, scroll_to_message, searchbox, sidebar, sidebar_named, text_input, trace_updates, watch, web *(also `craft_ui::prelude::TestApp`)*
- **struct** `UpdateTrace` — fields mounted, unmounted, work, changed, unchanged, recomputed
- **trait** `ControlName` — items (1) with_role

### `craft_ui::text`

- **enum** `FontFeature` — variants TabularNums, ProportionalNums, LiningNums, OldstyleNums, SlashedZero, Ordinal, DiagonalFractions, SmallCaps, AllSmallCaps, NoLigatures, CaseSensitive, StylisticSet1, StylisticSet2, StylisticSet3, StylisticSet4 · constants ALL · methods (3) as_exhaustive, bit, into_exhaustive
- **enum** `TextWrap` — variants Greedy, Balance, Pretty · constants ALL · methods (2) as_exhaustive, into_exhaustive
- **function** `add_font` — (data)
- **function** `font_stack` — (families)
- **function** `missing_glyphs` — (text, fallbacks)
- **function** `system_fallback_source` — (c)
- **function** `system_font_source` — (family)
- **static** `INTER`
- **struct** `GlyphPlanes` — fields ids, x, y · methods (4) get, is_empty, len, with_capacity
- **struct** `PlacedGlyph` — fields id, x, y
- **struct** `SpanStyle` — fields weight, italic, color, decoration, family
- **struct** `TextFormat` — fields size, weight, italic, tracking, line_height, rtl, auto, family, features, stretch
- **type_alias** `FallbackSource`
- **type_alias** `FontKey`
- **type_alias** `FontSource`

### `craft_ui::theme`

- **enum** `ColorToken` — variants Accent, AccentForeground, Accordion, Background, BaseBlue, BaseBlueLight, BaseCyan, BaseCyanLight, BaseGreen, BaseGreenLight, BaseMagenta, BaseMagentaLight, BaseRed, BaseRedLight, BaseYellow, BaseYellowLight, Border, Caret, Chart1, Chart2, Chart3, Chart4, Chart5, ChartBearish, ChartBullish, ChartGrid, Danger, DangerForeground, DescriptionListLabelForeground, DragBorder, DropTarget, Foreground, GroupBox, GroupBoxForeground, Info, InfoForeground, InputBorder, LinkActiveForeground, LinkForeground, LinkHoverForeground, ListActive, ListActiveBorder, List, ListEven, ListHead, ListHighlightForeground, ListHover, Muted, MutedForeground, Overlay, Popover, PopoverForeground, PrimaryActive, Primary, PrimaryForeground, PrimaryHover, ProgressBar, Ring, Scrollbar, ScrollbarThumb, ScrollbarThumbHover, SecondaryActive, Secondary, SecondaryForeground, SecondaryHover, Selection, SidebarAccent, SidebarAccentForeground, Sidebar, SidebarBorder, SidebarForeground, SidebarPrimary, SidebarPrimaryForeground, Skeleton, SliderBar, SliderThumb, StatusBar, StatusBarBorder, Success, SuccessForeground, Switch, TabActive, TabActiveForeground, Tab, TabForeground, TabBar, TabBarSegmented, TableActive, TableActiveBorder, Table, TableEven, TableHead, TableHeadForeground, TableHover, TableRowBorder, TitleBar, TitleBarBorder, Warning, WarningForeground, WindowBorder · constants ALL, Card, CardForeground, Destructive, DestructiveForeground · methods (3) as_exhaustive, into_exhaustive, name · implements From, Names *(also `craft_ui::prelude::ColorToken`)*
- **enum** `FontToken` — variants Sans, Mono · constants ALL · methods (2) as_exhaustive, into_exhaustive · implements Names
- **enum** `RadiusToken` — variants Sm, Md, Lg, Xl, Full · constants ALL · methods (2) as_exhaustive, into_exhaustive · implements Names
- **enum** `SpaceToken` — variants Xs, Sm, Md, Lg, Xl, Xxl · constants ALL · methods (2) as_exhaustive, into_exhaustive · implements From, Names
- **enum** `TextToken` — variants Xs, Sm, Base, Lg, Xl, Xxl · constants ALL · methods (2) as_exhaustive, into_exhaustive · implements Names
- **function** `colors` — () *(also `craft_ui::prelude::colors`)*
- **function** `radius` — (token)
- **function** `space` — (token)
- **function** `text_step` — (token)
- **function** `theme` — () *(also `craft_ui::prelude::theme`)*
- **struct** `ControlMetrics` — fields height, padding_x, gap, radius, text_size, line_height, indicator, icon
- **struct** `ControlScale` — fields x_small, small, medium, large · methods (2) metrics, metrics_mut
- **struct** `FontStack`
- **struct** `Scales`
- **struct** `Theme` — fields name, dark, radius, motion, controls · methods (21) color, component, control, dark, extension, font, has_extension, light, radius_of, space, text_step, wireframe, with, with_accent, with_control, with_controls, with_extension, with_font, with_radius, with_space, with_text *(also `craft_ui::prelude::Theme`)*
- **struct** `ThemeColors` — fields accent, accent_foreground, accordion, background, blue, blue_light, cyan, cyan_light, green, green_light, magenta, magenta_light, red, red_light, yellow, yellow_light, border, caret, chart_1, chart_2, chart_3, chart_4, chart_5, chart_bearish, chart_bullish, chart_grid, danger, danger_foreground, description_list_label_foreground, drag_border, drop_target, foreground, group_box, group_box_foreground, info, info_foreground, input, link_active, link, link_hover, list_active, list_active_border, list, list_even, list_head, list_highlight_foreground, list_hover, muted, muted_foreground, overlay, popover, popover_foreground, primary_active, primary, primary_foreground, primary_hover, progress_bar, ring, scrollbar, scrollbar_thumb, scrollbar_thumb_hover, secondary_active, secondary, secondary_foreground, secondary_hover, selection, sidebar_accent, sidebar_accent_foreground, sidebar, sidebar_border, sidebar_foreground, sidebar_primary, sidebar_primary_foreground, skeleton, slider_bar, slider_thumb, status_bar, status_bar_border, success, success_foreground, switch, tab_active, tab_active_foreground, tab, tab_foreground, tab_bar, tab_bar_segmented, table_active, table_active_border, table, table_even, table_head, table_head_foreground, table_hover, table_row_border, title_bar, title_bar_border, warning, warning_foreground, window_border
- **struct** `ThemeEdit` — fields colors, radius, dark, motion, offers · methods (7) apply, color, dark, motion, new, offers, radius · implements Refine *(also `craft_ui::prelude::ThemeEdit`)*
- **struct** `ThemeRef`
- **struct** `TypeStep` — fields size, line_height
- **trait** `ThemeExtension` — items (1) derive

### `craft_ui::trace`

- **constant** `SPEC_VERSION`
- **enum** `Kind` — variants Action, Check, Section
- **enum** `Status` — variants Passed, Failed, Skipped, Pending, Other · methods (1) as_str
- **function** `check` — (said, failed)
- **function** `offer` — (tests)
- **function** `offered` — ()
- **function** `record` — (f)
- **function** `record_with` — (capture, f)
- **function** `recording` — ()
- **function** `run` — (name, capture, f)
- **function** `section` — (level, name)
- **struct** `Action` — fields window, target, size, background, frame, attachment, duration_us, work
- **struct** `Attachment` — fields name, content_type, path, body
- **struct** `Capture` — fields svg · methods (1) svg
- **struct** `Offered` — fields suite, name, file, test · methods (2) path, run
- **struct** `Report` — fields tests, tool, environment · methods (8) attachments, count, environment, new, to_chrome_trace, to_json, to_junit, write
- **struct** `Step` — fields name, status, kind, at_us
- **struct** `Test` — fields name, status, duration, start, stop, suite, file_path, line, message, trace, steps, attachments · methods (7) actions, at, checks, checks_after, in_suite, named, passed

### `craft_ui::url`

- **constant** `DEFAULT_SCHEMES`
- **enum** `UrlError` — variants NoScheme, Scheme, Character, NoHost, Empty · implements Display
- **struct** `Url` — methods (7) as_str, borrow, from_static, into_owned, parse, parse_with_schemes, scheme · implements Display

### `craft_ui::view`

- **enum** `Grid` — implements Arrangement *(also `craft_ui::prelude::Grid`)*
- **enum** `Kind` — variants Sequence, Grid, Overlay
- **enum** `Overlay` — implements Arrangement *(also `craft_ui::prelude::Overlay`)*
- **enum** `Sequence` — implements Arrangement *(also `craft_ui::prelude::Sequence`)*
- **struct** `AnyItem` — implements Aligns, FluentBuilder, Grows, ItemBuilder, ItemOps, Margins, Orders, Spans *(also `craft_ui::prelude::AnyItem`)*
- **struct** `Bounds` — fields x, y, width, height · methods (8) bottom, center, contains, inset, intersect, new, right, union *(also `craft_ui::prelude::Bounds`)*
- **struct** `Canvas` — methods (12) arc_to, circle, close, cubic_to, fill, line_to, move_to, quad_to, rect, scene, stroke, text *(also `craft_ui::prelude::Canvas`)*
- **struct** `ElementRef` — methods (18) active_item, bounds, contains, edits_text, focus, focus_step, focus_stops, focus_within, focused_in_role, focused_inside, from_window, is_focused, is_hovered, role, scroll_into_view, submit, tab_past, to_window *(also `craft_ui::prelude::ElementRef`)*
- **struct** `GridItem` — implements Aligns, FluentBuilder, ItemBuilder, ItemOps, Margins, Orders, Spans *(also `craft_ui::prelude::GridItem`)*
- **struct** `ItemSpec`
- **struct** `OverlayItem` — implements FluentBuilder, Insets, ItemBuilder, ItemOps, Margins *(also `craft_ui::prelude::OverlayItem`)*
- **struct** `SequenceItem` — implements Aligns, FluentBuilder, Grows, ItemBuilder, ItemOps, Margins, Orders *(also `craft_ui::prelude::SequenceItem`)*
- **trait** `Arrangement` — items (2) Item, KIND
- **trait** `FluentBuilder` — items (3) when_some, when_none, map *(also `craft_ui::prelude::FluentBuilder`)*
- **trait** `ItemBuilder`

### `craft_ui::web`

- **function** `encode` — (scene, background, out, icons)
- **function** `encode_frame` — (frame, background, out, icons)
- **function** `encode_layers` — (frame, out, icons)
- **function** `frame_valid` — (words)
- **struct** `WebApp` — methods (45) a11y_action, accessibility_json, accessibility_update, char_rects, commit, compose, copy_text, cut_text, drop_file_handles, drop_files, frame, frame_passes, glyph_outline, harness, icon, ime_rect, inspect, key_composing, key_down, key_repeat, layers, next_wakeup, password_kind, paste, pointer_cancel, pointer_contact, pointer_cursor, pointer_down, pointer_leave, pointer_move, pointer_move_held, pointer_up, repaint_all, replace_text, request_close, resize, rx, select_text, set_maximized, set_pixel_scale, text_input_state, touch, type_text, wheel, write_accessibility_patch · implements Host

### `craft_ui::web::host`

- **function** `a11y` — ()
- **function** `a11y_action` — (id, action)
- **function** `a11y_patch` — (reset)
- **function** `a11y_ptr` — ()
- **function** `a11y_update` — (reset)
- **function** `app` — (f)
- **function** `assistive_touch` — (kind, x, y, t)
- **function** `browser_language` — ()
- **function** `browser_time_zone` — ()
- **function** `char_bounds` — (start, end)
- **function** `click` — (target)
- **function** `clipboard_out` — ()
- **function** `commit` — ()
- **function** `compose` — ()
- **function** `compositing` — (on)
- **function** `copy` — ()
- **function** `cursor` — ()
- **function** `cut` — ()
- **function** `file_drag` — (kind, x, y, allowed, modifier_bits)
- **function** `file_request` — ()
- **function** `file_result` — (id, kind)
- **function** `flash_updates` — (on)
- **function** `flashing` — ()
- **function** `frame` — (now)
- **function** `frame_ptr` — ()
- **function** `glyph` — (font, glyph)
- **function** `glyph_ptr` — ()
- **function** `icon` — (id)
- **function** `icon_ptr` — (id)
- **function** `image_changed` — (id)
- **function** `image_ptr` — (id)
- **function** `image_size` — (id)
- **function** `image_version` — (id)
- **function** `ime` — ()
- **function** `ime_ptr` — ()
- **function** `input` — (text)
- **function** `inspect` — (x, y)
- **function** `key_down` — (code, modifier_bits)
- **function** `language` — (tag)
- **function** `layers_len` — ()
- **function** `layers_ptr` — ()
- **function** `locale` — (code)
- **function** `long_press_feedback` — ()
- **function** `mark` — ()
- **function** `numbers_ptr` — ()
- **function** `open_url` — ()
- **function** `paste` — ()
- **function** `paste_requested` — ()
- **function** `pick_files` — (options)
- **function** `pixel_scale` — (scale)
- **function** `pointer` — (kind, x, y, button_code, modifier_bits)
- **function** `pref` — (code, on)
- **function** `repaint_all` — ()
- **function** `replace` — (start, end, anchor, caret)
- **function** `resize` — (width, height)
- **function** `script` — ()
- **function** `select` — (anchor, caret)
- **function** `start` — (width, height, app)
- **function** `text_buffer` — (len)
- **function** `text_input` — ()
- **function** `text_ptr` — ()
- **function** `time_zone` — (zone)
- **function** `touch` — (kind, x, y, t)
- **function** `updates` — ()
- **function** `updates_ptr` — ()
- **function** `wall_time` — (millis)
- **function** `wheel` — (x, y, dx, dy, modifier_bits)

### `craft_ui::web::op`

- **constant** `DAMAGE`
- **constant** `GLYPHS`
- **constant** `ICON`
- **constant** `IMAGE`
- **constant** `PATH`
- **constant** `POP_CLIP`
- **constant** `PUSH_CLIP`
- **constant** `PUSH_LAYER`
- **constant** `PUSH_TRANSFORM`
- **constant** `QUAD`
- **constant** `SHIFT`

### `craft_ui::window`

- **enum** `OpenRequest` — variants File, Url
- **function** `apart` — (f)
- **function** `open` — (request)
- **function** `open_window` — (title, size, app)
- **function** `request_close` — ()
- **function** `take_window_requests` — ()
- **struct** `Window` — methods (3) enter, is_current, new · implements Drop
- **struct** `WindowRequest` — fields title, size, app

### Re-exported from other crates into `craft_ui`

- `craft_ui::ModelDefault` = `craft_macros::ModelDefault`
- `craft_ui::ViewState` = `craft_macros::ViewState`
- `craft_ui::computed` = `craft_macros::computed`
- `craft_ui::debug::set_stages` = `craft_scene::stages::set_stages`
- `craft_ui::debug::take_stages` = `craft_scene::stages::take_stages`
- `craft_ui::exhaustive::AlertVariant` = `crate::components::alert_variant_views::Owned`
- `craft_ui::exhaustive::AlertVariantRef` = `crate::components::alert_variant_views::Ref`
- `craft_ui::exhaustive::Align` = `crate::style::align_views::Owned`
- `craft_ui::exhaustive::AlignRef` = `crate::style::align_views::Ref`
- `craft_ui::exhaustive::Background` = `crate::style::background_views::Owned`
- `craft_ui::exhaustive::BackgroundRef` = `crate::style::background_views::Ref`
- `craft_ui::exhaustive::ButtonVariant` = `crate::components::button_variant_views::Owned`
- `craft_ui::exhaustive::ButtonVariantRef` = `crate::components::button_variant_views::Ref`
- `craft_ui::exhaustive::CloseReason` = `crate::components::close_reason_views::Owned`
- `craft_ui::exhaustive::CloseReasonRef` = `crate::components::close_reason_views::Ref`
- `craft_ui::exhaustive::Color` = `crate::style::color_views::Owned`
- `craft_ui::exhaustive::ColorRef` = `crate::style::color_views::Ref`
- `craft_ui::exhaustive::ColorToken` = `crate::theme::color_token_views::Owned`
- `craft_ui::exhaustive::ColorTokenRef` = `crate::theme::color_token_views::Ref`
- `craft_ui::exhaustive::Decoration` = `crate::style::decoration_views::Owned`
- `craft_ui::exhaustive::DecorationRef` = `crate::style::decoration_views::Ref`
- `craft_ui::exhaustive::DescriptionLayout` = `crate::components::description_layout_views::Owned`
- `craft_ui::exhaustive::DescriptionLayoutRef` = `crate::components::description_layout_views::Ref`
- `craft_ui::exhaustive::DialogEntrance` = `crate::components::dialog_entrance_views::Owned`
- `craft_ui::exhaustive::DialogEntranceRef` = `crate::components::dialog_entrance_views::Ref`
- `craft_ui::exhaustive::Dir` = `crate::style::dir_views::Owned`
- `craft_ui::exhaustive::DirRef` = `crate::style::dir_views::Ref`
- `craft_ui::exhaustive::Direction` = `crate::style::direction_views::Owned`
- `craft_ui::exhaustive::DirectionRef` = `crate::style::direction_views::Ref`
- `craft_ui::exhaustive::Display` = `crate::style::display_views::Owned`
- `craft_ui::exhaustive::DisplayRef` = `crate::style::display_views::Ref`
- `craft_ui::exhaustive::Edge` = `crate::components::edge_views::Owned`
- `craft_ui::exhaustive::EdgeRef` = `crate::components::edge_views::Ref`
- `craft_ui::exhaustive::Fact` = `crate::condition::fact_views::Owned`
- `craft_ui::exhaustive::FactRef` = `crate::condition::fact_views::Ref`
- `craft_ui::exhaustive::Fill` = `crate::style::fill_views::Owned`
- `craft_ui::exhaustive::FillRef` = `crate::style::fill_views::Ref`
- `craft_ui::exhaustive::FontToken` = `crate::theme::font_token_views::Owned`
- `craft_ui::exhaustive::FontTokenRef` = `crate::theme::font_token_views::Ref`
- `craft_ui::exhaustive::GroupBoxVariant` = `crate::components::group_box_variant_views::Owned`
- `craft_ui::exhaustive::GroupBoxVariantRef` = `crate::components::group_box_variant_views::Ref`
- `craft_ui::exhaustive::Inset` = `crate::style::inset_views::Owned`
- `craft_ui::exhaustive::InsetRef` = `crate::style::inset_views::Ref`
- `craft_ui::exhaustive::Justify` = `crate::style::justify_views::Owned`
- `craft_ui::exhaustive::JustifyRef` = `crate::style::justify_views::Ref`
- `craft_ui::exhaustive::Key` = `crate::events::key_views::Owned`
- `craft_ui::exhaustive::KeyRef` = `crate::events::key_views::Ref`
- `craft_ui::exhaustive::KitAction` = `crate::keymap::kit_action_views::Owned`
- `craft_ui::exhaustive::KitActionRef` = `crate::keymap::kit_action_views::Ref`
- `craft_ui::exhaustive::KitMessage` = `crate::strings::kit_message_views::Owned`
- `craft_ui::exhaustive::KitMessageRef` = `crate::strings::kit_message_views::Ref`
- `craft_ui::exhaustive::Length` = `crate::style::length_views::Owned`
- `craft_ui::exhaustive::LengthRef` = `crate::style::length_views::Ref`
- `craft_ui::exhaustive::LineHeight` = `crate::style::line_height_views::Owned`
- `craft_ui::exhaustive::LineHeightRef` = `crate::style::line_height_views::Ref`
- `craft_ui::exhaustive::Locale` = `crate::strings::locale_views::Owned`
- `craft_ui::exhaustive::LocaleRef` = `crate::strings::locale_views::Ref`
- `craft_ui::exhaustive::MarginValue` = `crate::style::margin_value_views::Owned`
- `craft_ui::exhaustive::MarginValueRef` = `crate::style::margin_value_views::Ref`
- `craft_ui::exhaustive::Motion` = `crate::motion::motion_views::Owned`
- `craft_ui::exhaustive::MotionRef` = `crate::motion::motion_views::Ref`
- `craft_ui::exhaustive::MouseButton` = `crate::events::mouse_button_views::Owned`
- `craft_ui::exhaustive::MouseButtonRef` = `crate::events::mouse_button_views::Ref`
- `craft_ui::exhaustive::PaintOp` = `crate::paint::paint_op_views::Owned`
- `craft_ui::exhaustive::PaintOpRef` = `crate::paint::paint_op_views::Ref`
- `craft_ui::exhaustive::Part` = `crate::name::part_views::Owned`
- `craft_ui::exhaustive::PartRef` = `crate::name::part_views::Ref`
- `craft_ui::exhaustive::PathCommand` = `crate::paint::path_command_views::Owned`
- `craft_ui::exhaustive::PathCommandRef` = `crate::paint::path_command_views::Ref`
- `craft_ui::exhaustive::Placement` = `crate::graph::placement_views::Owned`
- `craft_ui::exhaustive::PlacementRef` = `crate::graph::placement_views::Ref`
- `craft_ui::exhaustive::Position` = `crate::style::position_views::Owned`
- `craft_ui::exhaustive::PositionRef` = `crate::style::position_views::Ref`
- `craft_ui::exhaustive::Pref` = `crate::condition::pref_views::Owned`
- `craft_ui::exhaustive::PrefRef` = `crate::condition::pref_views::Ref`
- `craft_ui::exhaustive::RadiusToken` = `crate::theme::radius_token_views::Owned`
- `craft_ui::exhaustive::RadiusTokenRef` = `crate::theme::radius_token_views::Ref`
- `craft_ui::exhaustive::Role` = `crate::a11y::role_views::Owned`
- `craft_ui::exhaustive::RoleRef` = `crate::a11y::role_views::Ref`
- `craft_ui::exhaustive::Size` = `crate::components::size_views::Owned`
- `craft_ui::exhaustive::SizeRef` = `crate::components::size_views::Ref`
- `craft_ui::exhaustive::SpaceToken` = `crate::theme::space_token_views::Owned`
- `craft_ui::exhaustive::SpaceTokenRef` = `crate::theme::space_token_views::Ref`
- `craft_ui::exhaustive::State` = `crate::a11y::state_views::Owned`
- `craft_ui::exhaustive::StateRef` = `crate::a11y::state_views::Ref`
- `craft_ui::exhaustive::TabVariant` = `crate::components::tab_variant_views::Owned`
- `craft_ui::exhaustive::TabVariantRef` = `crate::components::tab_variant_views::Ref`
- `craft_ui::exhaustive::TextAlign` = `crate::style::text_align_views::Owned`
- `craft_ui::exhaustive::TextAlignRef` = `crate::style::text_align_views::Ref`
- `craft_ui::exhaustive::TextToken` = `crate::theme::text_token_views::Owned`
- `craft_ui::exhaustive::TextTokenRef` = `crate::theme::text_token_views::Ref`
- `craft_ui::exhaustive::ToastTransitionStatus` = `crate::components::toast_transition_status_views::Owned`
- `craft_ui::exhaustive::ToastTransitionStatusRef` = `crate::components::toast_transition_status_views::Ref`
- `craft_ui::exhaustive::Transform` = `crate::style::transform_views::Owned`
- `craft_ui::exhaustive::TransformRef` = `crate::style::transform_views::Ref`
- `craft_ui::hot` = `craft_planes::hot`
- `craft_ui::intl::CalendarAlgorithm` = `icu_datetime::preferences::CalendarAlgorithm`
- `craft_ui::keymap::Action` = `craft_macros::Action`
- `craft_ui::messages` = `craft_macros::messages`
- `craft_ui::models` = `craft_macros::models`
- `craft_ui::name` = `craft_macros::name`
- `craft_ui::open_enum` = `craft_macros::open_enum`
- `craft_ui::prelude::Action` = `crate::keymap::Action`
- `craft_ui::prelude::Axis` = `craft_flat::declare::Axis`
- `craft_ui::prelude::Cancellation` = `crate::rx::Cancellation`
- `craft_ui::prelude::GridTemplate` = `craft_flat::declare::GridTemplate`
- `craft_ui::prelude::LastLine` = `craft_flat::declare::LastLine`
- `craft_ui::prelude::Lu` = `craft_flat::declare::Lu`
- `craft_ui::prelude::Model` = `crate::rx::Model`
- `craft_ui::prelude::ModelDefault` = `crate::ModelDefault`
- `craft_ui::prelude::Track` = `craft_flat::declare::Track`
- `craft_ui::prelude::ViewState` = `crate::ViewState`
- `craft_ui::prelude::component_test` = `crate::testing::component_test`
- `craft_ui::prelude::computed` = `crate::computed`
- `craft_ui::prelude::lens` = `crate::rx::lens`
- `craft_ui::prelude::messages` = `crate::messages`
- `craft_ui::prelude::models` = `crate::models`
- `craft_ui::prelude::name` = `crate::name`
- `craft_ui::prelude::open_enum` = `crate::open_enum`
- `craft_ui::prelude::ui_test` = `crate::testing::ui_test`
- `craft_ui::prelude::view` = `crate::rx::view`
- `craft_ui::rx::Cancellation` = `craft_planes::Cancellation`
- `craft_ui::rx::Lens` = `craft_planes::Lens`
- `craft_ui::rx::Model` = `craft_planes::Model`
- `craft_ui::rx::Stream` = `craft_planes::Stream`
- `craft_ui::rx::lens` = `craft_planes::lens`
- `craft_ui::rx::view` = `craft_macros::view`
- `craft_ui::testing::component_test` = `craft_macros::component_test`
- `craft_ui::testing::ui_test` = `craft_macros::ui_test`
- `craft_ui::view` = `craft_macros::view`
