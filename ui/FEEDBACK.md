# Developer feedback workbook

Every row of *Rust UI Developer Feedback* (sheet "Developer feedback",
rows 5 to 108) and its "Suggested test", as run against craft_ui. A row is
**tested** (the test named, and the fix it needed, if any), or **out of
scope**, with the reason. Tests are in `tests/feedback_*.rs` and
`tests/developer_feedback.rs`, named `rowNN_…` after the sheet row.

Of the 104 rows: 94 tested (one, the rebuild-time budget, opt-in with `--ignored`), 10 out of scope (a platform craft_ui does not target, or no release yet).

| Row | Area | Request | Status |
| --- | --- | --- | --- |
| 5 | Authoring and styling | Read the hierarchy at a glance | tested: feedback_authoring row05 |
| 6 | Authoring and styling | Give recurring appearances names | tested: feedback_authoring row06 |
| 7 | Authoring and styling | Keep local customization close | tested: feedback_authoring row07 (inspector names the build site: `graph::record_sites`) |
| 8 | Authoring and styling | Use typed Rust with working IDE support | tested: feedback_authoring row08, `compile_fail` doc tests on `Button` |
| 9 | Authoring and styling | Expose roles and variants on stock controls | tested: feedback_authoring row09 |
| 10 | Authoring and styling | Allow component-scoped visual rules | tested: feedback_authoring row10 |
| 11 | Authoring and styling | Make interaction states declarative | tested: feedback_authoring row11 (fix: a disabled control drops its press and hover styles) |
| 12 | Authoring and styling | Provide theme choices that preserve contrast | tested: feedback_authoring row12 (fix: `Theme::with_accent` derives foregrounds) |
| 13 | Authoring and styling | Define boundaries for theme overrides | tested: feedback_authoring row13 |
| 14 | Authoring and styling | Let teams restyle behavior and author new widgets | tested: feedback_authoring row14 |
| 15 | Authoring and styling | Give containers meaningful child slots | tested: feedback_authoring row15 (new: `Header` with start/title/end slots) |
| 16 | Authoring and styling | Ship a coherent component collection | tested: feedback_authoring row16 (new: `Field`, `TextInput::on_submit`/`node_ref`) |
| 17 | State, identity and async | Handle a simple local edit in ordinary Rust | tested: feedback_state row17 |
| 18 | State, identity and async | Scale explicit messages across components | tested: feedback_state row18 |
| 19 | State, identity and async | Keep component-local state and task lifetime together | tested: feedback_state row19 |
| 20 | State, identity and async | Preserve row identity while its fields change | tested: feedback_state row20 |
| 21 | State, identity and async | Avoid manual invalidation for sparse changes | tested: feedback_state row21 (new: `Harness::work` counts layout and paint apart) |
| 22 | State, identity and async | Handle programmatic changes without feedback loops | tested: developer_feedback row22 |
| 23 | State, identity and async | Keep signal access safe across suspension | tested: feedback_state row23 |
| 24 | State, identity and async | Make component-state order hard to misuse | tested: developer_feedback row24 |
| 25 | State, identity and async | Share results without threading plumbing through the tree | tested: feedback_state row25 |
| 26 | State, identity and async | Make destruction and late events predictable | tested: feedback_state row26 |
| 27 | State, identity and async | Offer a safe route back to the UI thread | tested: feedback_state row27 (fix: a task woken from another thread was never polled; the waker is now shared) |
| 28 | State, identity and async | Keep domain rules single-sourced | tested: feedback_state row28 |
| 29 | State, identity and async | Let multiple contributors isolate domain logic | tested: feedback_state row29 |
| 30 | Layout and large collections | Express relationships directly on resize | tested: developer_feedback row30 |
| 31 | Layout and large collections | Allow a flexible child anywhere among siblings | tested: developer_feedback row31 |
| 32 | Layout and large collections | Size grids and popups correctly on first display | tested: developer_feedback row32 |
| 33 | Layout and large collections | Support editable, sortable, virtual data grids | tested: feedback_layout row33 (new: `virtual_list_by`, keyed rows; the focused row stays mounted) |
| 34 | Layout and large collections | Keep the reading position as content changes above it | tested: feedback_layout row34 (fix: app scroll offsets apply after the layout they need; new: key anchoring, `anchor_end`) |
| 35 | Layout and large collections | Expose list visibility and scroll-to-item operations | tested: feedback_layout row35 (new: `ListHandle::visible`, `scroll_to`, `scroll_to_end`, `at_end`) |
| 36 | Layout and large collections | Keep overlays usable at window and display edges | tested: feedback_layout row36 (new: submenus; fix: sideways flip at the window edge, menus fit the window and scroll, keyboard focus scrolls into view) |
| 37 | Layout and large collections | Adapt to compact and wide windows in the same app | tested: feedback_layout row37 |
| 38 | Layout and large collections | Compose screen-space and world-space interfaces | tested: feedback_layout row38 |
| 39 | Layout and large collections | Support ordinary form editing inside repeated rows | tested: developer_feedback row39 |
| 40 | Layout and large collections | Keep stable widget identity independent of labels | tested: developer_feedback row40 |
| 41 | Input, text and access | Keep IME composition visible and correctly positioned | tested: feedback_input row41 |
| 42 | Input, text and access | Do not make focus traversal consume text-editing shortcuts | tested: developer_feedback row42 |
| 43 | Input, text and access | Separate visual restyling from caret scrolling | tested: feedback_input row43 (fix: a single-line field follows its caret after edits and caret moves only, never on a restyle) |
| 44 | Input, text and access | Preserve expected native selection and clipboard behavior | tested: developer_feedback row44 |
| 45 | Input, text and access | Support bidirectional editing as well as display | tested: feedback_input row45 |
| 46 | Input, text and access | Make grapheme deletion well defined | tested: developer_feedback row46 |
| 47 | Input, text and access | Discover fonts for user-supplied scripts and symbols | tested: feedback_input row47 (new: `text::set_fallback_source`, `system_fallback_source`: platform fonts found per character, collections included) |
| 48 | Input, text and access | Support translation reordering, plurals and diagnostics | tested: feedback_input row48 (new: `rx::msg_styled` styles arguments wherever a translation moves them) |
| 49 | Input, text and access | Expose the right semantic name on the right control | tested: feedback_input row49 (new: `aria_description`; a field's hint is on the control) |
| 50 | Input, text and access | Allow screen readers to read ordinary static content | tested: developer_feedback row50 |
| 51 | Input, text and access | Preserve accessible identity beyond the viewport | tested: feedback_input row51 (new: `ListHandle::focus`; fix: focus handlers called while a handler runs were dropped) |
| 52 | Input, text and access | Define focus for off-screen data cells | tested: feedback_input row52 (the focused row stays mounted out of view) |
| 53 | Input, text and access | Give screen-reader users meaningful navigation feedback | tested: feedback_input row53 (new: `Element::live`, `Role::Status`, `Harness::announcements`) |
| 54 | Input, text and access | Resolve nested scrolling and selection by input device | tested: feedback_input row54 |
| 55 | Input, text and access | Make directional navigation predictable | tested: feedback_input row55 (new: `arrow_navigation`, spatial focus by arrows or a gamepad) |
| 56 | Input, text and access | Keep focus and Back/Escape behavior consistent in overlays | tested: developer_feedback row56 |
| 57 | Input, text and access | Support locale-aware numerical editing | tested: feedback_input row57 (new: `NumberInput`, edit and display forms per region) |
| 58 | Input, text and access | Respect terminal selection and scrollback | out of scope: craft_ui draws to a canvas or a window and has no terminal backend; there is no terminal selection or scrollback to respect |
| 59 | Input, text and access | Respect keyboard command and menu conventions | tested: feedback_input row59 (new: `MenuBar`) |
| 60 | Desktop, mobile and hosts | Integrate external files and deep links with a running app | tested: feedback_hosts row60 (new: `window::open`, `Ui::on_open`). Forwarding a second launch to the running instance (single-instance IPC) is the host's and not done |
| 61 | Desktop, mobile and hosts | Manage multiple real windows and reject destructive closes | tested: feedback_hosts row61 (fix: the desktop runner exited on any close request; new: `window::request_close`, `Ui::on_close_request`). Several OS windows per app are not supported: modal children are drawn overlays |
| 62 | Desktop, mobile and hosts | Support drag and drop across application boundaries | tested: feedback_hosts row62 (new: `drag_data`, `on_drop`, `events::drop_data`; desktop file drops). Dragging out to the file manager needs an OS drag source winit lacks: not done |
| 63 | Desktop, mobile and hosts | Provide integrated desktop shell primitives | tested: feedback_hosts row63 (new: `platform::copy`, `Platform::write_clipboard`) |
| 64 | Desktop, mobile and hosts | Preserve pointer capture and coordinates across display scales | tested: feedback_hosts row64 |
| 65 | Desktop, mobile and hosts | Allow established and new UI to coexist | out of scope: there is no other native toolkit to coexist with. On the web, craft_ui already runs as one canvas inside an existing page next to its DOM UI |
| 66 | Desktop, mobile and hosts | Embed under a host-owned window or event loop | tested: feedback_hosts row66 (craft_ui has no event loop: the host drives it) |
| 67 | Desktop, mobile and hosts | Share Rust behavior while using the platform’s own UI | out of scope: craft_ui is the UI layer itself; sharing a Rust core under SwiftUI or Compose shells is an architecture choice outside it |
| 68 | Desktop, mobile and hosts | Expose mobile services through supported adapters | out of scope: no mobile platform layer (purchases, haptics, store reviews) exists to adapt |
| 69 | Desktop, mobile and hosts | Survive device configuration changes | tested: feedback_hosts row69 |
| 70 | Desktop, mobile and hosts | Integrate Rust into an existing Qt team’s codebase | out of scope: no Qt or QML integration |
| 71 | Rendering and resources | Keep mature custom canvases reusable | tested: feedback_render row71 |
| 72 | Rendering and resources | Let controls coexist with GPU or media surfaces | tested: gpu/tests/images.rs row72 (new: `crate::image` (`add`, `update`, `external`), `Element::image`, `PaintOp::Image`, wire `IMAGE` (Verus grammar re-verified), canvas and GPU drawing; an external texture is sampled with no copy) |
| 73 | Rendering and resources | Differentiate idle work from animation work | tested: feedback_render row73_74 (new: `next_wakeup`, `Wakeup`, `rx::set_task_waker`; fix: the desktop runner woke every 16 ms when idle) |
| 74 | Rendering and resources | Give animations an independent wakeup schedule | tested: feedback_render row73_74 |
| 75 | Rendering and resources | Make cache reuse correct under relevant input changes | tested: feedback_render row75 |
| 76 | Rendering and resources | Measure real sparse edits and structural changes separately | tested: feedback_render row76 (frames checked against full repaints) |
| 77 | Rendering and resources | Make large tables cheap without rebuilding hidden cells | tested: developer_feedback row77 |
| 78 | Rendering and resources | Give embedded targets a realistic rendering path | tested: feedback_embedded row78 (new: `craft_ui::soft`, a software renderer drawing a line at a time into the caller's buffer, RGB565 out; boxes, text, images and clips, but no shadows, paths or icons) |
| 79 | Rendering and resources | Respect reduced-motion preferences throughout the interface | tested: feedback_render row79 (fix: flings coasted under reduced motion) |
| 80 | Rendering and resources | Offer sufficient visual effects for product-specific design | tested: feedback_render row80 (translucency; there is no backdrop blur) |
| 81 | Tooling, testing and delivery | Offer meaningful compiler diagnostics and understandable signatures | tested: errors.rs (trybuild snapshot; fix: `IntoView` names a child of the wrong type and says what to write) |
| 82 | Tooling, testing and delivery | Hot-reload changes while keeping the current interaction | tested: feedback_tooling row82 (theme, recipe and string edits at runtime keep the typed text, focus and popups). Code changes need a rebuild: there is no hot patching of Rust |
| 83 | Tooling, testing and delivery | Support live visual inspection | tested: developer_feedback row83 |
| 84 | Tooling, testing and delivery | Preview an isolated component with realistic data | tested: feedback_tooling row84 |
| 85 | Tooling, testing and delivery | Refactor across the UI and application-language boundary | tested: feedback_tooling row85 (one language: ids and handlers are Rust items; a stale name is a compile error) |
| 86 | Tooling, testing and delivery | Keep interactive edit and build times tolerable | tested: feedback_tooling row86 (ignored by default: it times an incremental rebuild against a 10 s budget; 1.1 s measured on 16 cores) |
| 87 | Tooling, testing and delivery | Keep release and CI builds viable | tested: feedback_tooling row87_108 (the release wasm's size budget; measured 2026-12-02: 3.73 MB raw, 0.92 MB brotli, about 31 s incremental wasm build). Cold CI build times need the team's runner |
| 88 | Tooling, testing and delivery | Test controls using roles and names | tested: developer_feedback row88 |
| 89 | Tooling, testing and delivery | Provide deterministic rendering tests that are cheap to run | tested: feedback_tooling row89 |
| 90 | Tooling, testing and delivery | Inspect the history of state changes | tested: feedback_tooling row90 (the input log replays deterministically; there is no time-travel UI) |
| 91 | Tooling, testing and delivery | Keep documentation and published examples synchronized | tested: feedback_tooling row91 (examples and doc examples are compiled and run by `cargo test`) |
| 92 | Tooling, testing and delivery | Document version and adoption costs | tested: doc tests of `craft_ui::upgrading` (each breaking change with compiled before-and-after code) |
| 93 | Tooling, testing and delivery | Make clean installation and distribution an exercised workflow | out of scope: no packaging, signing or installer tooling exists to exercise |
| 94 | Tooling, testing and delivery | Make licensing understandable for the intended distribution | tested: feedback_tooling row94 (MIT, declared in every crate's manifest and in LICENSE) |
| 95 | Tooling, testing and delivery | Let platform integrations use the existing Rust ecosystem | tested: gpu/tests/images.rs row95 (a PNG decoded by the `png` crate, shown as plain RGBA) |
| 96 | Tooling, testing and delivery | Expose the release and configuration that enable assistive software | tested: feedback_tooling row96 |
| 97 | Tooling, testing and delivery | Show a path through toolchain and SDK setup | tested: feedback_tooling row97 |
| 98 | Tooling, testing and delivery | Avoid forcing users to name opaque generated types | tested: feedback_tooling row98 (new: `ElementRef::focus_within`) |
| 99 | Tooling, testing and delivery | Make wrong widget references fail visibly | tested: feedback_tooling row99 (fix: `Harness::text` read a wrong id as empty text; it now fails naming the id, at the caller's line) |
| 100 | Web and interoperability | Retain the productivity of existing web UI skills | tested: feedback_web row100 (Tailwind-named builders, Rust handlers) |
| 101 | Web and interoperability | Keep interface and server domain types aligned | tested: feedback_web row101 (one Rust domain type for the UI's validation and the server's handler) |
| 102 | Web and interoperability | Integrate mature third-party components without excessive glue | out of scope: craft_ui draws to one canvas and cannot host DOM or JavaScript components; a chart is painted with `Element::paint` |
| 103 | Web and interoperability | Handle slow starts and disabled JavaScript gracefully | out of scope: no server rendering; the app runs once its wasm has loaded |
| 104 | Web and interoperability | Make hydration mismatches easy to diagnose | out of scope: no server rendering, so there is no hydration to mismatch |
| 105 | Web and interoperability | Allow stylesheets, tooling and local exceptions to coexist | tested: feedback_web row105 (new: the inspector's layers name the recipe a look came from and the inline line that overrode it) |
| 106 | Web and interoperability | Make platform-specific WebView differences visible | out of scope: craft_ui does not run in a system WebView; on the web it is a canvas in the browser's page |
| 107 | Web and interoperability | Distinguish cancelling a request from hiding its stale result | tested: feedback_web row107 |
| 108 | Web and interoperability | Set resource budgets for the delivery target | tested: feedback_tooling row87_108 (payload budget; 0.92 MB brotli, about 2.5 s at 3 Mbit/s before the first frame) |

## Design tests (the workbook's second sheet)

Each scenario runs end to end in `tests/feedback_design.rs`.

| Scenario | Test | Notes |
| --- | --- | --- |
| An editable ledger | `an_editable_ledger` | fix: a number field being edited reads its text in the region it was typed in; on a region change it writes the edit form again (`intl::set_region` is now reactive) |
| A reading-position-stable timeline | `a_reading_position_stable_timeline` | |
| An international text field | `an_international_text_field` | |
| A nested input surface | `a_nested_input_surface` | |
| A virtualized screen-reader outline | `a_virtualized_screen_reader_outline` | |
| A background search | `a_background_search` | |
| A team-authored control | `a_team_authored_control` | |
| A desktop document lifecycle | `a_desktop_document_lifecycle` | |
