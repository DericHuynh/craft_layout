# bit platform (Butil, Bswup, Besql→Bsqlite) vs a craft_ui platform layer

Sources: `github.com/bitfoundation/bitplatform` (MIT), shallow clone at
`/tmp/claude-0/s/988108980968/scratchpad/ext/bitplatform` (develop, Dec 2026). Issue titles are from the GitHub
REST search. Issue bodies could not be read because this session has no API access to that repo. bitplatform.dev
was not fetched. Only short excerpts are quoted below.

**Naming note.** Besql no longer exists as a package. Issue #14197 ("The Besql project merge into the new
Bsqlite") folded it into `src/Utilities/Bsqlite` (`Bit.Bsqlite`), and the release notes say "Move from `Bit.Besql` to
`Bit.Bsqlite`". This report covers Bsqlite and uses Besql's issue history as the record of what went wrong.

**Correction to the brief.** craft_ui *does* use wasm-bindgen, behind the `bindgen` feature. `export_app!` in
`ui/src/web/host.rs` declares every `craft_*` export with `#[wasm_bindgen]`. The exports take numbers only, and text
crosses through the `text_buffer`/`text_ptr` shared buffers. `ui/gpu/src/web.rs` uses `web_sys` and `wasm_bindgen`
directly for WebGPU.

---

## 1. What each project is

### 1.1 Butil: "the browser platform, in C#"

**API shape.**
- About 140 injectable services, one per browser API. The roster is in `src/Butil/interop-manifest.txt` line 2 and
  includes `Window`, `Document`, `Navigator`, `Clipboard`, `LocalStorage`/`SessionStorage`, `Cookie`, `Keyboard`,
  `Screen`, `VisualViewport`, `VirtualKeyboard`, `UserAgent`, `History`, `TextEditContext`, `OriginPrivateFileSystem`,
  `IndexedDb`, `Notification`, `Share` (via `Navigator`), and many more, up to WebXR, WebUSB and the built-in AI APIs.
- Each service is a plain class taking `IJSRuntime` through its constructor and marked
  `[ButilService(typeof(T))]`. `AddBitButilServices()` reflects over the assembly to register them as scoped, so the
  trimmer can drop the ones an app never injects.
- **Granularity is strictly 1:1 with the Web API.** Members are named after the DOM members, and every doc comment
  ends in an MDN link. `Clipboard` has `IsSupported`, `IsItemSupported`, `ReadText`, `WriteText`, `Read` and `Write`,
  which is exactly `navigator.clipboard`.
- Everything is async (`ValueTask`), because Blazor Server marshals over SignalR. An opt-in "fast invoke" path makes
  the few genuinely synchronous ones (storage, cookie, location) synchronous on WebAssembly.
- **Events.** Anything that attaches a listener returns a `ButilSubscription` (`IAsyncDisposable`, idempotent,
  swallows teardown errors). Anything holding a browser resource returns an `IAsyncDisposable` handle such as
  `TextEditContextHandle` or a media stream. As a safety net, the owning scoped service detaches whatever it
  registered when its scope ends.
- **High-frequency events** (pointer move, scroll, resize, observers) take a `MinInterval`. Throttling happens on the
  JS side, before marshaling, and is leading-edge with a trailing send so the last state is never lost.
  `preventDefault` still runs on every event (`Scripts/utils.ts`, `throttle`).
- **Missing APIs.**
  - Each service has an `IsSupported()` that is honest about why it might be false; for example, `Clipboard` notes
    it is false on plain `http://`.
  - Handle-returning calls return `null` when unsupported (`TextEditContext.Attach`).
  - Refusals the user can cause (dismissing a dialog, a permission or gesture missing) come back as `false`/`null`,
    not as exceptions.
  - During prerender, every read returns `default(T)`. The README admits this is indistinguishable from a real
    `false`.

**Implementation.**
- Each feature has one TypeScript file, `Scripts/<module>.ts`, that attaches `window.BitButil.<module>` as an object
  of plain functions. There are 173 modules.
- C# calls them by literal string ids (`"BitButil.clipboard.writeText"`). These literals are load-bearing: at publish,
  a build task reads the *trimmed* DLL, collects the surviving ids, and assembles a JS bundle containing only those
  modules. An app using Clipboard, LocalStorage and Window ships about 6 KB of JS instead of 321 KB. There is also a
  lazy `import()`-per-module mode.
- `build.mjs` enforces module size budgets: a warning over 250 lines, a failure over 400.
- Marshaling is System.Text.Json over `IJSRuntime`. Much of `src/CLAUDE.md` is about trimming/AOT hazards: anonymous
  types arriving as `{}`, `[DynamicDependency]` on every DTO, and source-generated contexts.
- Callbacks go through `DotNetObjectReference` to small internal "relay" classes, never to the service itself,
  because a reference to the service would root every method and therefore every JS module.
- Disposal: each module has a `disposeAll`. Services call it from `DisposeAsync` through `InvokeTeardown`, which skips
  modules that were never loaded.

**Testing.** This is heavier than the library itself.
- Playwright E2E runs against every host: standalone WebAssembly, Server, Auto and MAUI BlazorWebView. It drives
  deterministic harness pages (`Samples/Core/Pages/E2EPage.razor`).
- Hosting tests include a **prerender sweep** that calls every public member of every service during a static
  render and asserts that nothing throws or hangs.
- A trimming harness diffs `interop-manifest.txt`, a generated contract of every `[JSInvokable]` id, payload member
  and service. The README treats a diff there as "a real interop change, not noise".
- Benchmarks hold per-module weight budgets and interop-cost budgets.
- An MCP server is itself under test.

**Known complaints** (189 issues titled "Butil"; most are internal work items):
- #14314: keyboard shortcuts blocked a key's own action by default and couldn't tell where the key was pressed. The
  fix added per-key "is the target editable" logic.
- #10844: missing disposal of JS objects.
- #13206: `Document.SetDir` sent `Rtl` instead of `rtl`, an enum-marshaling leak.
- Build and trimming pain: #13137, #13926, #13891, #13819, #13134, and #15320 (the contract test broke because the
  bundle created a `TextEncoder` as it loaded).
- #13218: a circular dependency on MAUI.
- #13866: crash at launch on iOS 27.
- #14402/#14475: security fixes.
- Missing sample projects (#14149).

The pattern is that the cost lies in the *plumbing* (marshaling, trimming, bundling, disposal), not in the API
design.

### 1.2 Bswup: "Blazor PWA on steroids"

**Shape.**
- A page script, `bit-bswup.js` (1420 lines TS), is configured by `<script>` attributes or a global object.
- A service worker, `bit-bswup.sw.js` (2479 lines), is pulled in with
  `importScripts('_content/Bit.Bswup/bit-bswup.sw.js')` and configured through `self.*` globals: `assetsInclude`,
  `assetsExclude`, `externalAssets`, `prohibitedUrls`, `serverHandledUrls`, `isPassive`, `errorTolerance`,
  `maxRetries`, `enableIntegrityCheck`, `cacheVersion`, `mode`, and about 30 more.
- A single global handler, `bitBswupHandler(type, data)`, receives a message stream: `updateFound`, `stateChanged`,
  `downloadStarted`, `downloadProgress {percent, index, asset}`, `downloadFinished {firstInstall, reload, cleanup}`,
  `updateReady`, `updateNotFound`, `updateCheckFailed`, and `error {reason, fatal, firstInstall, url, hash}`.
- A small page API: `BitBswup.checkForUpdate()`, `persistStorage()`, `skipWaiting()`, `forceRefresh(filter)`.
- An optional splash/progress component, plus a **cleanup worker** (`bit-bswup.sw-cleanup.js`). This is a
  self-destructing worker that purges the caches and unregisters, as a kill switch for clients stuck on a bad worker.

**Ideas worth noting** (README, "Upgrading to v-10-6-0"):
- Cache buckets are versioned by the asset-manifest hash and namespaced by scope.
- The install downloads inside `waitUntil`, and `updateReady` fires only once the new version is fully staged.
- A first install that goes completely silent triggers a stall watchdog (default 60 s) that boots from the network.
- Lax or strict error tolerance, with retry and exponential backoff plus jitter for transient failures only; a 404 or
  an integrity mismatch is never retried.
- Registration uses `updateViaCache: 'none'`.
- Optional `navigator.storage.persist()`.
- With multiple tabs, accepting an update makes the other tabs reload on `controllerchange`.
- Prompt-then-reload (`AutoReload=false`) avoids losing in-page state.
- `Range` requests get real 206 responses from the cache.

**Testing.**
- Playwright E2E suites: `UpdateTests`, `InstallResilienceTests`, `RecoveryTests`, `WorkerRoutingTests`,
  `ForcePrerenderTests`.
- A Node harness (`Tests/bit-bswup-js/harness.js`) runs the *built* worker inside a `vm` context with a fake
  `self`/`caches`/`fetch`, and drives it through captured `install`/`fetch`/`message` listeners.
- Hosting tests and MCP tests.

**Complaints** (103 issues). Almost all are lifecycle edge cases:
- **The app failing to start at all** when the service worker was unavailable or registration failed: #10709, #10725,
  #10767, #10786.
- #12396: Ctrl+F5 broke Blazor's start.
- #13664: an installed PWA on Android/iOS is hard to update and can stay on the loading screen.
- #15656: the cached shell can't start a Server circuit after 5 minutes.
- #15479: AlwaysPrerender doesn't open the cached app when the server is down.
- #8082 (open since 2024): can't change the version query string.

Lesson: the update state machine is where all the bugs live, and every new option multiplies its states.

### 1.3 Besql, now Bsqlite: EF Core on SQLite in the browser

**Shape.**
- EF Core, unmodified, over a Bsqlite ADO.NET connection.
- SQLite 3.53 (wa-sqlite) runs in a **dedicated worker**.
- SQL batches and results cross as one transferred binary buffer each: no JSON, no base64.
- Storage is pluggable through `IBsqliteStorageProvider`: `opfs` (OPFSCoopSyncVFS, sync engine build, smallest),
  `indexeddb` (IDBBatchAtomicVFS, JSPI or Asyncify build), `cache-storage`, `in-memory`, and `file-system` for
  native hybrid apps.
- Selection is declarative: `UseStorage(s => s.Prefer("opfs").Fallback("indexeddb"))`.
- **Selection rules worth copying** (`docs/storage.md`, README "Honest storage"):
  - Existing data outranks preference, and the choice is sticky.
  - A non-persistent fallback requires `AllowNonPersistentFallback()`.
  - A failed open names every candidate and why each was rejected.
  - Cross-backend migration copies, verifies the SQLite header, and only then flips.
- **Each provider declares capabilities** (persistent, multiple connections, concurrent reads, relaxed durability,
  ATTACH, page size, execution context), and "the core enforces every capability generically, never by a backend's
  name". `ProbeAsync` "reports unavailability rather than throwing".
- Live queries: an update hook reports committed changes per table, including across tabs.
- Export/restore of a plain SQLite file, and `DeleteAsync` across every backend so sign-out leaves nothing behind.
- `docs/limits.md` is a table of what the browser cannot do and exactly how the library reports it. For example, the
  synchronous APIs throw an exception that names the async overload, because `Atomics.wait` is forbidden on the main
  thread.

**Testing.**
- `Bit.Bsqlite.Testing` ships an in-process transport for browser-free unit tests.
- It also ships a **conformance kit** (`BsqliteStorageProviderConformanceTests`,
  `BsqliteStorageEngineConformanceTests`) that every storage provider, first-party or not, must pass.
- E2E covers every VFS in a real browser, and Node tests cover the JS that needs no browser.

**Besql's complaints**, which are why it was rewritten:
- #7534: deleted the offline database on page refresh.
- #13410: `SaveChangesAsync` returned before the database was stored.
- #13508: copied the whole database into a Blob on every store.
- #9403: memory leak.
- #9811: demand for synchronous APIs.
- #10204: lock issues during migrations.
- #10068/#10679: IL linker and iOS compiled-model problems.

These are the classic failures of persisting with whole-file snapshots: durability not tied to completion, O(size)
writes, and races at load. Bsqlite fixed them by moving to real VFSes in a worker.

---

## 2. Assessment as abstractions

| | Granularity | Leaky? | Missing-API handling | Verdict for us |
|---|---|---|---|---|
| **Butil** | 1:1 with Web APIs | Deliberately leaky: it *is* the browser, in C#. Every gesture, HTTPS and permission precondition is documented rather than abstracted away | `IsSupported()` per service, null handles, refusals as false/null, prerender defaults (silent) | A good *binding* layer, but not a platform abstraction. It is the web-sys/gloo niche for .NET. It doesn't help a desktop or test host at all. |
| **Bswup** | One capability (offline/update) | Little leakage; the 40 knobs are the leak | Boots without a service worker, a watchdog, a kill-switch worker | A good capability-level design with over-configuration. Take its *rules*, not its code. |
| **Bsqlite** | Capability-level (a database), with a pluggable backend contract | Honest: limits are declared and enforced | Prefer/fallback chain, probes, an explicit opt-in to non-persistence, errors that name every candidate | The best abstraction of the three. Its provider contract, capability declaration, conformance kit and "honest storage" rules transfer directly. SQL/EF itself does not. |

**The key finding for our bug: Butil's 1:1 wrapper reproduces exactly our mistake.**
- `Publics/TextEditContext.cs` and `Scripts/editContext.ts` expose `updateText`, `updateSelection`,
  `updateControlBounds` and `updateSelectionBounds`.
- They have **no `characterboundsupdate` listener and no `updateCharacterBounds`** (grep: zero hits).
- The doc comment says what you take on ("telling the platform where the surface is"), but the API shape doesn't
  force it.

A 1:1 wrapper hands you the verbs; it doesn't encode the *protocol obligations*. "Keep the context's text, selection
and per-character bounds in sync every time layout or selection changes, or the OS's handles, candidate window and
magnifier land in the wrong place" is not a verb. A capability-level interface makes that obligation the shape of
the API: "each frame, the focused field publishes a `TextInputState` with its text window, selection, composition
and geometry". This is the core argument for going capability-level.

---

## 3. Comparison with other projects

- **web-sys and gloo.**
  - web-sys is generated 1:1 from WebIDL and gated by feature per interface; it is Butil's binding tier, minus the
    services.
  - gloo is the ergonomic mid-layer (`gloo-events::EventListener` detaches on drop, `gloo-storage`, `gloo-timers`).
    The Rust idiom for Butil's `ButilSubscription` is RAII on drop.
  - Either would be an *implementation detail* of a web host and never the app-facing API. Our current choice is a
    hand-written JS glue plus numeric exports, which keeps the wasm small and the no_std core free of web-sys. That is
    the right call for the core. web-sys is fine in `craft_ui_gpu` or a future `craft_ui_web` host crate.
- **winit.**
  - Abstracts windows and the event loop. Platform specifics go in extension traits (`WindowExtWebSys`,
    `EventLoopExtMacOS`), and unsupported calls are documented no-ops.
  - Its IME is capability-level, but thin: `set_ime_allowed`, `set_ime_cursor_area`, and
    `Ime::{Preedit, Commit}` events. There is no surrounding text and no selection, which is why our desktop host
    calls only those (`desktop/src/lib.rs` ~409, 584).
  - It has no clipboard; that is left to `arboard`.
  - Lesson: winit is the floor, not the ceiling. Our trait has to carry more than winit can deliver, and the desktop
    impl fills in what it can.
- **Tauri plugins.**
  - Each capability (clipboard-manager, fs, dialog, notification, opener, store, sql, haptics, deep-link) is a plugin
    with Rust commands, JS guest bindings and Kotlin/Swift mobile code.
  - Capabilities are JSON/TOML files granting permission sets to windows. That security model is per-origin and
    per-window, which suits a webview running untrusted content.
  - Take the capability-sized split (clipboard, opener, dialog, notification, store, haptics) and the explicit
    permission state. Skip the ACL machinery: we have one trusted app in one wasm module.
- **Flutter.**
  - Platform channels are named async message channels with a codec (`MethodChannel`), with Pigeon to generate typed
    stubs.
  - The engine embedder API is a C ABI: the embedder supplies surfaces, task runners, a platform-message callback and
    vsync.
  - The relevant prior art is the `flutter/textinput` channel: `TextInput.setEditingState` (text, selection base and
    extent, composing range), `setEditableSizeAndTransform`, `setMarkedTextRect`, `setCaretRect`, and
    `setClient(inputType, inputAction, autocorrect, autofillHints)`.
  - Flutter **web** is our exact architecture: a canvas (CanvasKit) plus a semantics DOM tree plus a hidden native
    `<input>`/`<textarea>` that it sizes and transforms to sit *exactly over the editable*, with the full editing
    state mirrored into it. That is why native selection handles, autofill and the IME work there.
  - Take: one generic message channel for low-rate capabilities, *plus* a dedicated, fully specified text-input
    protocol.
- **Capacitor.**
  - Plugins are capability-level JS interfaces (`Share.share`, `Haptics.impact`, `Preferences.get/set`, `Clipboard`,
    `App.addListener('appStateChange')`, `Keyboard`), each with a web implementation as a fallback and native ones.
  - It has `Capacitor.isPluginAvailable()`, and unimplemented methods reject with `UNIMPLEMENTED`.
  - Each plugin has `checkPermissions`/`requestPermissions`.
  - One bridge carries every call: `callbackId` plus JSON messages.
  - This is the closest model for our app-facing API: capability-sized, async results, explicit "unavailable", and
    one transport.
- **Dioxus.**
  - `document::eval(js)` returns a channel (`send`/`recv`). It is the universal escape hatch: untyped, string JS, and
    different per renderer.
  - `dioxus-sdk` offers cross-platform hooks (storage, clipboard, geolocation, window size, system theme) with
    per-platform impls.
  - Take an escape hatch for app authors, as a *named* message channel rather than eval. Don't build features on it.
- **Slint.** The most relevant, since it is also a Rust UI that is a renderer and supports no_std.
  - `slint::platform::Platform` has `create_window_adapter`, `run_event_loop`, `duration_since_start`,
    `set_clipboard_text(text, ClipboardType)`, `clipboard_text`, and `debug_log`. A `WindowAdapter` supplies
    size/scale/request_redraw/renderer.
  - `WindowAdapter::input_method_request(InputMethodRequest::{Enable, Update, Disable}(InputMethodProperties))`
    carries `text`, `cursor_position`, `anchor_position`, `preedit_text`/`preedit_offset`, `cursor_rect_origin` and
    `cursor_rect_size`, `anchor_point`, `input_type`, and `clip_rect`.
  - That is precisely the capability-level `TextInputBridge` we're missing.
  - Backends are winit, Qt, LinuxKMS and an MCU software renderer; the core stays no_std.
- **egui/eframe** (not asked for, but closest to what we already have).
  - Each frame returns a `PlatformOutput`: `copied_text`, `open_url`, `cursor_icon`, `ime { rect, cursor_rect }`,
    `events`, and the accesskit update. The host drains it.
  - Our `platform::Requests` queue and the `craft_open_url` "drain after each input event" pattern are the same idea.
  - egui web also uses a hidden text-agent `<input>`, and has had years of mobile selection and IME issues from
    mirroring too little state into it.

Summary: the ecosystem converges on capability-level traits in the core (Slint, Capacitor, Tauri, dioxus-sdk) and
1:1 bindings only inside host implementations (web-sys, Butil). For text input specifically, it converges on a rich
state-sync protocol (Flutter, Slint), not on a caret rect.

---

## 4. Recommendation for craft_ui

### 4.1 Where we are

- **What already exists.**
  - `ui/src/platform.rs` has a `Platform` trait: `open_url`, `primary_is_command`, `write_clipboard`, `window`,
    `today`, `window_controls`.
  - It is installed with `env::set(env::Platform, Some(..))`. `Requests` is the default implementation, and it queues
    calls for a host that can't be called into (web) and for tests.
  - Preferences arrive as env keys (`ReducedMotion`, `WindowActive`, `Pref(..)`, `PrimaryIsCommand`) through
    `craft_pref(code, on)`.
  - That is already the right skeleton: inversion of control, a queue as the fake, and reactive env keys for host
    state.
- **Gaps found while reading.**
  1. **Text input bridge** (`web/craft-canvas.js` ~578–611):
     - The EditContext only ever holds uncommitted composition text and is cleared after each update.
     - `updateSelectionBounds` and `updateControlBounds` both get the caret rect.
     - `characterboundsupdate` answers with the caret rect for the whole composition.
     - So the OS never knows the field's text, selection or geometry. That breaks Android's handles and magnifier,
       autocorrect context, and accessibility of the editing position. `ime_rect` is the only geometry the core
       exports (`WebApp::ime_rect`, `craft_ime`).
  2. **The accessibility mirror is selectable.** `applyAccessibility` creates opacity-0 `span`/`h*`/`a` elements with
     real `textContent` at 1px font size. It sets no `user-select: none` or `-webkit-touch-callout: none` on the
     layer (only the canvas has them, lines 217–218). A long press or a drag of a native handle on Android can extend
     a DOM selection into the mirror, whose glyphs sit at the boxes' top-left corners. This may contribute to "handles
     way outside the highlight, up in the sidebar". It is a cheap fix, and worth checking alongside item 1.
  3. **`platform::copy()` is never drained on the web.** `craft-canvas.js` only handles `copy`/`cut`/`paste` events
     for the selection; `take_clipboard_requests` is read only in `tests/feedback_hosts.rs`. So `platform::copy` (a
     "Copy link" button) silently does nothing in the browser.
  4. **The desktop host has no clipboard at all.** It has no `write_clipboard` and no paste path (`desktop/src/lib.rs`
     has no clipboard code), and `WindowEvent::DroppedFile` is the only file path in.
  5. **Platform knowledge is split three ways:**
     - roughly 40 `craft_*` exports with ad hoc numeric codes (`pref` codes 0–6, pointer kinds);
     - JS feature checks keyed on *whether an export exists* (`if (k.craft_compose && 'EditContext' in window)`);
     - one 1655-line glue file mixing the 2D renderer, input, IME, the a11y mirror, clipboard, prefs and devtools.

### 4.2 Should we have a capability-level platform layer? Yes, by extending what exists, not by copying Butil.

**Shape.** Grow `platform.rs` into a small set of capability traits, or one trait with grouped methods; both are fine
given `dyn` and default methods. Every method has a default meaning "unsupported", and an implementation exists for
web, desktop and test.

| Capability | Direction | Notes |
|---|---|---|
| `TextInput` (bridge) | app→host every frame the focused field changes; host→app edits | See 4.3. The most important one. |
| `Clipboard` | write: app→host, drained inside a gesture. Read: host→app as `Input::Paste` (web can only read in a paste event or with permission) | Already half there. |
| `OpenUrl` | app→host, drained inside a gesture | Exists. |
| `Window` / viewport | host→app env keys: size, scale, **safe-area insets, virtual keyboard rect (VisualViewport / `navigator.virtualKeyboard`)**, maximized, active | Mostly env keys; add insets and keyboard. |
| `Lifecycle` | host→app: visible/hidden, focus, `pagehide`/freeze → "save now" | `WindowActive` exists; add a flush hook. |
| `Prefs` | host→app env keys | Exists; give it named codes instead of 0–6. |
| `Files` | host→app drop/open (exists), app→host pick/save (File System Access API, else `<input type=file>`/download; desktop via rfd) | Later. |
| `Storage` / persistence | request/response, async | See 4.6. |
| `Share`, `Notifications`, `Haptics` | app→host requests with a result | Behind capability flags; web via `navigator.share`/`Notification`/`vibrate`. Low priority (FEEDBACK row 68 calls mobile services out of scope today). |

**No async in the core trait.** craft_ui is no_std+alloc with a frame loop and reactive inputs, so results come back
as `Input` events (as paste already does), not Futures. A request carries an id, and the result arrives later as
`Input::PlatformResult { id, outcome }`, where `outcome` is `Ok(..) | Unsupported | Denied | Dismissed | Failed(msg)`,
taking Butil's "refusals are values, not exceptions". A `Platform` call returns a `RequestId` (or nothing for
fire-and-forget). This also suits Blazor-Server-like remoting (`ui/src/remote.rs`) for free.

**Where it lives.**
- *App-wide* (`ui_local`, as `PLATFORM` is today): clipboard, open_url, storage, share, notifications, prefs that are
  per-app.
- *Window-local* (`window_local!`): text input state, viewport, safe areas, keyboard inset, active/visibility,
  maximized. These follow the window, as `env::set` keys already do for "window-wide" values.
- Install with `env::set(env::Platform, ..)` as now. Don't add a DI container; the env system already is one.

### 4.3 TextInputBridge: fix the bug class, not just the bug

Define one state struct that the focused editable publishes, modeled on Slint's `InputMethodProperties` and
Flutter's `setEditingState` plus `setEditableSizeAndTransform`. The core computes it; hosts only forward it.

```text
TextInputState {
  surrounding: String,          // the field's text, or a window of ±N chars around the selection (offset given)
  surrounding_offset: usize,    // where `surrounding` starts in the field, in UTF-16 units for the web
  selection: (anchor, focus),   // in surrounding's units
  composition: Option<Range>,
  control_rect: Rect,           // the field's box, window coordinates
  selection_rect: Rect,         // the selection's bounding box (not the caret, unless the selection is collapsed)
  char_rects: fn(range) -> [Rect],  // answered on demand (characterboundsupdate asks for a range)
  input_kind, enter_action, autocapitalize, multiline, secure,
}
```

- **Web.** Keep the EditContext path, but mirror the real text window and selection into it:
  - `updateText` and `updateSelection` on every change;
  - `updateControlBounds(control_rect)` and `updateSelectionBounds(selection_rect)`;
  - answer `characterboundsupdate` from layout through a `craft_char_bounds(start, end)` export.
  - Edits from the context become diffs (replace range with text) instead of "commit whatever is in the context".
  - Keep the fallback: a hidden `<textarea>` *sized and placed over the field*, holding the same text and selection
    (Flutter web's strategy). Firefox and Safari need it, since EditContext is Chromium-only.
- **Desktop.** winit only takes `set_ime_cursor_area`, so pass `selection_rect`; the rest is ignored. AccessKit
  already carries text and selection for screen readers.
- **Test.** The Harness records the last `TextInputState`. A test asserts that the selection rect lies inside the
  field and that the char rects match the layout. This is exactly the regression test the Android bug needed.

### 4.4 The JS side's shape

**Three channels, by rate:**
1. **Hot typed exports stay as they are:** pointer, key, wheel, touch, frame, glyph, the a11y update. Numbers only,
   no allocation, once per event or frame.
2. **One typed request/event channel for everything low-rate.**
   - `craft_platform_out() -> len` drains the queued requests (encoded with the existing `json.rs` or `wire.rs`)
     into `text_out`.
   - `craft_platform_in()` takes host events and results from `text_in`.
   - **The page drains it after every input event**, which keeps `window.open`, `clipboard.writeText`,
     `navigator.share` and fullscreen inside the user gesture, as `openRequested()` already does. It also drains
     after each frame.
   - Typed on both ends: a Rust enum, and a JS `switch` on `kind`. This replaces one export per feature and the magic
     `pref` codes.
   - This is Capacitor's and Flutter's single bridge, without stringly method names.
3. **The text-input protocol** (4.3): a state read per frame, plus the char-bounds callback.

**Split `craft-canvas.js` into capability modules**, taking Butil's best structural rule ("one module is one small set
of features", with a line budget):
- `draw2d.js`, `input.js`, `text-input.js` (EditContext plus a textarea fallback), `clipboard.js`, `prefs.js`
  (matchMedia, visibility, viewport, safe areas), `a11y.js` (already exported as `applyAccessibility`),
  `platform.js` (the request switch) and `devtools.js`.
- Each module exports `supported()` and `attach(exports, canvas)`, and returns a detach function, following the
  `ButilSubscription` idea.
- Skip runtime lazy-loading and bundle trimming: the glue is 78 KB next to a 9.2 MB gallery wasm.

**Optional escape hatch for app authors.** A named message channel, `platform::message("myapp.foo", bytes)`,
delivered to a page-registered handler, with replies coming back as input. It is Dioxus `eval` without the string
JS. Don't build kit features on it.

### 4.5 Feature detection and fallbacks

- At start, the host announces what it can do: one `Capabilities` bitset (clipboard-write, clipboard-read,
  share, notifications, haptics, file-pick, file-save, storage-persistent, edit-context, virtual-keyboard-api…) as
  an env key (`env::Capabilities`). Components read it reactively. A Share button hides itself, or a menu shows
  "Copy link" instead.
- That is Butil's `IsSupported`, but **pushed once into reactive state** rather than polled asynchronously.
- Per call, `Unsupported` is still a possible outcome, because a capability can be revoked (permissions, losing a
  secure context).
- Fallbacks live **in the host implementation when they are mechanical**: EditContext falls back to a textarea, and
  `clipboard.writeText` falls back to `execCommand('copy')` inside the gesture. They live **in the app/kit when they
  change UX** (share vs copy).
- **Never** return silent defaults the way Butil does during prerender; the README itself concedes that makes a
  genuine `false` indistinguishable.
- Mirror Bsqlite's rule: an unavailable capability *names why* (insecure context, no API, permission denied), so the
  gallery's devtools can show it.

### 4.6 Tests

- **The fake is the queue we already have.** Promote `Requests` into a `TestPlatform` the Harness owns:
  - it records every request with its id;
  - it lets a test script replies (`harness.platform().reply(id, Outcome::Denied)`, `.set_capabilities(..)`,
    `.paste("x")`);
  - it records the last `TextInputState` per window.
  `take_open_requests`/`take_clipboard_requests`/`take_window_ops` collapse into one `take_requests()`.
- **A conformance kit, after Bsqlite.** Write one Rust test suite per capability, generic over an implementation,
  that the desktop host, the test platform and the web host (via a headless browser) must all pass. Examples:
  - "write then read the clipboard round-trips";
  - "a request made outside a gesture is not lost; it drains on the next input";
  - "storage put/flush/get survives a reload".
- **JS modules tested in Node**, like `tests/a11y_dom.mjs` already does for `applyAccessibility`, and like Bswup's
  `vm` harness: feed a fake `EditContext`/`navigator.clipboard` and assert what the module calls. Keep the browser E2E
  for what only a browser shows, such as handle placement on Android Chrome.
- **A contract file**, like Butil's `interop-manifest.txt`: generate the list of `craft_*` exports and request kinds,
  and diff it in CI. This catches a silent renderer/glue mismatch like the gallery's copy of `craft-canvas.js`
  drifting.

### 4.7 Taking from Bswup (offline and updates for the gallery)

The gallery is a 9.2 MB wasm, `gallery/www`, with no manifest and no service worker. The rules worth taking matter
more than the code.

- **Take:**
  - versioned caches keyed by a content hash of the build;
  - precache inside `install`'s `waitUntil`;
  - fire "update ready" only when the update is fully staged;
  - **prompt-then-reload** instead of auto-reload (an editor must not lose state);
  - reload the other tabs on `controllerchange`;
  - `updateViaCache: 'none'` and `no-cache` headers for `sw.js`;
  - never cache the worker itself;
  - retry only transient failures, with backoff and jitter;
  - a first-install watchdog, and **boot from the network if the service worker fails or is missing** (Bswup's
    worst bug class was the app not starting);
  - a **kill-switch worker** checked into the repo before the first service worker ships;
  - `navigator.storage.persist()` at a high-signal moment;
  - check for updates on `visibilitychange`.
  - Update events can flow into the app as a `Lifecycle` input (`UpdateReady`), so a craft_ui toast offers "Reload".
    The pre-wasm splash has to stay HTML.
- **Don't take:**
  - the 40-option configuration surface;
  - the separate passive/prerender modes;
  - coupling to the framework's boot script;
  - a big progress-UI component.

  A single ~150–250-line `sw.js`, or Workbox if a dependency is acceptable, plus `manifest.webmanifest`, is enough.
  Use `WebAssembly.compileStreaming` from the cached response.

### 4.8 Taking from Besql/Bsqlite (persistence)

**Don't embed SQLite for UI state.** craft_planes families are keyed columnar stores (FAMILIES.md); their natural
persistence is a **keyed record store per family**, not SQL. wa-sqlite adds about 1 MB of engine plus a worker, and
EF-style async-only rules. SQL is worth it only if an *app* needs queries, and then it belongs in an optional crate.

**Take the contract and the honesty:**
- A `Storage` capability: namespaced key→bytes with `get`/`put`/`delete`/`list`/`flush`, results as input events,
  plus change notifications.
- Backends declare capabilities (persistent, cross-tab, atomic batch, sync-in-worker) and expose a `probe` that
  reports and never throws.
- Selection uses Prefer/Fallback: OPFS first (a worker with `createSyncAccessHandle`, which needs a worker), then
  IndexedDB, then memory only with an explicit opt-in. **Existing data outranks preference**, and migration copies,
  verifies, then flips.
- Desktop backend: files under the OS app-data dir (atomic rename). Test backend: in-memory with injectable failures.
- A conformance kit every backend passes.
- Cross-tab change events through BroadcastChannel feed family invalidation, like Bsqlite's live queries.
- Export/import as one file, and delete-everywhere for sign-out.

**Avoid Besql's mistakes explicitly:**
- No whole-database snapshot per save (#13508); write per record or as an append log with compaction.
- "Saved" is reported only after the backend acknowledges (#13410).
- Never clear storage during load or races at startup (#7534).
- Flush on `visibilitychange: hidden` / `pagehide`, because unload handlers are unreliable.

### 4.9 What NOT to take

- **1:1 browser-API wrappers as the app-facing API** (Butil's 140 services). They don't cover desktop or tests, they
  don't encode protocols (see their EditContext), and they are an unbounded maintenance surface. Use web-sys or
  hand JS inside the web host if needed.
- **Reflection/JSON marshaling with trimming annotations.** Most of Butil's complexity and bug history is plumbing we
  avoid by using numbers and shared buffers.
- **Prerender-style silent defaults.** Return `Unsupported` instead.
- **A DI service locator.** `env` already scopes and overrides.
- **Runtime lazy module loading and publish-time bundle trimming.** Not worth it at 78 KB of glue.
- **The 40-knob service worker.**
- **SQL/EF for UI state.**
- **The MCP and docs-site apparatus.** Nice, but it is their scale, not ours.
- **Tauri-style ACL permission files.** We run one trusted module.

### 4.10 Phased plan, smallest first

0. **Hotfixes, about a day each.**
   - `user-select: none; -webkit-touch-callout: none` on the a11y layer.
   - Drain `platform::copy` requests on the web inside the input gesture (`navigator.clipboard.writeText`, with an
     `execCommand` fallback).
   - Add a Harness test that the queue is drained by the web path (`tests/feedback_web.rs` or a Node test).
1. **The text-input bridge** (4.3). This fixes the Android handle bug class.
   - The core computes `TextInputState`, and the host gets `craft_text_input()` plus `craft_char_bounds(s, e)`.
   - `text-input.js` mirrors the text and selection into EditContext and the textarea fallback.
   - Harness assertions on the rects, and one real-device or emulator check on Android Chrome.
2. **The unified request/event channel.**
   - Replace the `Requests` queues and `craft_open_url` with `PlatformRequest` plus `Input::PlatformResult`.
   - Use named pref kinds instead of codes 0–6, and add the `env::Capabilities` bitset.
   - Add `TestPlatform` to the Harness.
   - The desktop host gets a clipboard (arboard), and with it copy/paste.
3. **Split `craft-canvas.js` into capability modules**, each with `supported()`/`attach()`/detach, plus Node tests per
   module and a generated export/request contract file diffed in CI.
4. **Viewport and lifecycle:** safe-area insets, the virtual keyboard rect (VisualViewport and
   `navigator.virtualKeyboard.overlaysContent`), visibility and freeze → a flush hook. All are env keys.
5. **Gallery PWA**: a manifest, a small service worker following 4.7, the kill-switch worker, and an "update ready"
   toast in craft_ui.
6. **Storage** (4.8): the trait, the memory and desktop-file backends, then an OPFS worker plus an IndexedDB
   fallback, the conformance kit, and a prototype of persisting one craft_planes family (gallery settings).
7. **On demand:** Share, Notifications, Haptics, file pick/save, and the named app message channel. Each one is a
   request kind, a JS module and a conformance test, nothing more.
