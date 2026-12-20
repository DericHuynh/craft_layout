# Splitting craft_ui's web build into multiple wasm modules

Read-only research, Dec 2026. Sources read: the worktree (`wt/ui`, `wt/reactive/planes`), Dioxus `main` @ 8868c61
(Dec 14 2026: `packages/wasm-split/*`, `packages/dx/src/build/{web,request}.rs`,
`notes/architecture/10-WASM-SPLIT.md`), Binaryen `main` (Dec 15 2026: `src/tools/wasm-split/*`,
`src/ir/module-splitting.{h,cpp}`), and the Leptos workspace manifest. Everything else (Emscripten, Flutter,
Blazor, Kotlin, V8) is from memory and marked *(unverified)* where it matters.

Measurements were run on the 06:23 gallery link (`wt-target/.../release/craft_ui_gallery.wasm`), the build that
`pub/craft_ui_gallery_bg.wasm` came from. It was re-run through wasm-bindgen 0.2.130 and `wasm-opt -Oz -g` to keep
names. The splitting experiment used Binaryen **version_133** `wasm-split --multi-split`. The scripts are in
`/tmp/claude-0/s/988108980968/scratchpad/split-research/scripts/` (`agg.py`, `segs.py`, `partition.py`), and the
split output is in `/tmp/claude-0/s/988108980968/scratchpad/split-research/splitout2/`.

---

## 0. TL;DR

- **Mechanism:**
  - **Code:** post-link splitting of the one LTO build.
    - Binaryen's `wasm-split --multi-split --no-placeholders` does the splitting itself.
    - A small tool of ours (`craft-split`) decides *what* goes where. It computes the partition from the
      relocation graph of the `--emit-relocs` link.
  - **Large static data:** content-hashed **asset files fetched as bytes** (fonts, ICU blobs, grammar tables). Data is
    not put in code chunks.
  - The guess in the brief holds. One refinement: use Binaryen, not Dioxus's walrus splitter, as the splitting engine.
- **Why post-link:** it is the only option that keeps one memory, one table, one allocator, one set of statics,
  one copy of each monomorphization and one TypeId space. With it, `ui_local!`/`app_local!`/`window_local!` and
  craft_planes need **no changes**.
  - Dynamic linking (PIC side modules) is unavailable on `wasm32-unknown-unknown`: rustc 1.100.1 says
    `dropping unsupported crate type dylib`.
  - The component model is shared-nothing by design.
- **Measured** on the current gallery, using a crude name-seeded partition into 21 chunks:

  | | raw | brotli |
  |---|---|---|
  | Whole module | 9.25 MB | 2.41 MB |
  | Primary after the split | 6.98 MB (−24.6%) | 1.91 MB (−21%) |

  - Total bytes across all modules grow only 0.9%.
  - With real split points in the source plus data assets, I estimate the primary at **5–6 MB raw**.
  - The single cheapest win is the component tests: **1.05 MB** of code (11%), which belong in their own chunk or
    out of the published build.
- **Caching:**
  - Code chunks are **invalidated on every build**, because a post-link split has no stable ABI between builds.
  - Data assets survive rebuilds.
  - So code splitting is a first-load optimization; only data chunks give cross-release cache reuse.
- **Safety rules:**
  - Chunks from two builds must never mix. Use hashed names, a manifest per build inside the one mutable `index.html`,
    and a build-id custom section checked before instantiation.
  - Keep old hashed files on the origin for several releases.

---

## 1. Options compared

| Option | Granularity | Shared memory / statics | Tooling maturity | Rust support today | Effort for us | Main risks |
|---|---|---|---|---|---|---|
| **A. Dioxus `wasm-split`** (walrus; `#[wasm_split]`, `lazy_loader!`; also used by Leptos `#[lazy]` via `wasm_split_helpers`) | Per async fn / lazy loader; chunks = split points + one "shared" chunk | Yes: one memory, table, stack pointer; chunks import main's exports | Shipped in dx 0.7 / cargo-leptos `--split`; young | Yes (stable, needs LTO, `-Clink-args=--emit-relocs`, debug symbols/names) | Medium: adopt the macro + lib, write our own loader/manifest | See §1.1: shared-chunk dedup is unimplemented, so code shared by two splits is **duplicated**; data symbols are **re-initialized** by each chunk that carries them; `extern "C"` with non-FFI Rust types; hardcoded `/{base}/assets/` URLs; only the first data segment is handled |
| **B. Binaryen `wasm-split --multi-split`** (+ our partition tool) | Any function set per module (manifest) | Yes: memory/table/globals exported by primary, imported by secondaries; **data stays in primary** | Mature engine (Emscripten's SPLIT_MODULE uses it), multi-split newer; still labelled "experimental" in the header | Language-agnostic; works on post-bindgen, post-`wasm-opt` modules (verified on our 9.2 MB module in 1.7 s) | Medium: we write the partitioner (~500–800 lines) + loader (~80 lines JS) | Partition quality is on us; cross-secondary calls go through the table (load order matters); names must survive to the split step (`-g`), then strip |
| **C. Emscripten `-sSPLIT_MODULE`** (profile-guided) | Two modules: primary (functions seen in the profile) + one secondary | Yes | Mature for C/C++ | Only via the emscripten target; we don't use it | High | Loading is triggered by a placeholder call, so it needs a synchronous load or JSPI *(unverified detail)*; one secondary = coarse |
| **D. Dynamic linking** (Emscripten MAIN_MODULE/SIDE_MODULE, PIC, GOT.mem/GOT.func, `dylink.0`) | Per library | Yes, via GOT and relocation at load | Mature in Emscripten (Pyodide) | **No on wasm32-unknown-unknown** (`dylib` dropped; checked). Possible only with emscripten target + PIC-rebuilt std (Pyodide-style) | Very high | Not compatible with wasm-bindgen; PIC costs size and speed (GOT indirection); each side module brings its own std/alloc monomorphizations unless carefully deduped; generics can't cross the boundary without instantiation in the dependent |
| **E. Component model** (WIT, `wasm-tools compose`, jco) | Per component | **No**: shared-nothing, each component has its own linear memory; values copied by the canonical ABI | Mature in Wasmtime; browser only through jco transpile | Good (`wasm32-wasip2`, cargo-component) | High | Each component carries its own core/alloc/craft_ui copy (anti-reuse); the UI graph, craft_planes arenas, text system can't be shared; every call copies. Viable only for coarse isolated *services* (e.g., a syntax highlighter in a worker), not UI code |
| **F. Separate independent wasm apps per feature** (iframe/worker/micro-frontend) | Per app | No | Trivial | Yes | Low | Duplicates the core per app; separate statics; message passing |
| **G. Data-only assets** (fonts, ICU blobs, grammar tables fetched as bytes) | Per asset | n/a (bytes copied into wasm memory) | Trivial | Yes | Low | API change: data becomes async (needs a loading state) |
| **H. Lazy runtimes elsewhere** | | | | | | |
| — Blazor lazy assemblies | Per assembly | Yes (the .NET VM loads IL) | Mature | n/a | | Works because a VM interprets/JITs loaded IL; the trimmer analyzes lazy assemblies with the app, so shared code stays in the base *(unverified)*. This is really option G (code as data) |
| — Flutter dart2wasm deferred imports | Per `deferred as` library | WasmGC: no linear-memory layout to share; types are shared through imports | Newer *(unverified status)* | n/a | | GC languages split more easily, because there is no linear memory, table or address layout to keep consistent |
| — Kotlin/Wasm, Go, TinyGo | Single module | | | n/a | | No production code splitting that I know of *(unverified)* |
| — wasm-bindgen `--split-linked-modules` | n/a | n/a | | | | **Not wasm splitting.** It writes `#[wasm_bindgen(module = …)]` JS snippets as separate files instead of inlining them (checked in `wasm-bindgen --help`). It matters to `artifact.sh` only if we ever add JS snippets |

### 1.1 Dioxus wasm-split, read closely

**How it works:**
- Every split point is an `async fn`. The macro turns its body into a `#[no_mangle] extern "C"` export,
  `__wasm_split_00<module>00_export_<hash>_<name>`.
- It declares a matching import from `./__wasm_split.js` and gates calls with a thread-local `LazySplitLoader` future.
- The CLI then:
  - reads the **pre-bindgen** module (`--emit-relocs`) to build a call graph from relocations (code, data and table
    refs);
  - computes what is reachable from main and from each split point;
  - uses walrus to emit main plus one module per split point plus "chunks".
- Main's calls to split functions become `call_indirect` through stubs, and split modules write their functions into
  holes in the shared table.
- The JS `makeLoad`:
  - fetches the chunk;
  - imports main's memory, table, `__stack_pointer`, `__tls_base` and every main export;
  - instantiates the chunk;
  - calls back into Rust through the table.

**Problems found in the code as of Dec 14 2026:**
- **The shared-chunk dedup does nothing.** In `build_split_chunks`, the loop over each split's reachable graph only
  `continue`s; it never inserts into `funcs_used_by_chunks`. The "shared" chunk is therefore always empty. Any code
  reachable from two split points and not from main is **copied into both modules**: duplicated bytes and duplicated
  monomorphizations.
- **Data re-initialization hazard.**
  - `emit_split_module` gives each split module its "unique" data symbols (reachable minus main) as active data
    segments at their original addresses.
  - Because of the duplication above, a data symbol shared by two splits is written again when the second module
    loads. This would reset, for example, a `Local<T>` (`OnceCell` + init fn pointer, so it lives in `.data`) that the
    first module had already initialized. This is my reading of the code; I did not reproduce it.
- Only the first data segment is touched ("wasm-bindgen makes data segments … even *touching* those will break …").
- It requires names/debug symbols and LTO (it warns otherwise).
- It re-emits modules through walrus, and `wasm-opt` runs on each piece separately.
- Chunk URLs are hardcoded as `"/{base_path}/assets/{url}"`, which a relative-path artifact host can't use.
- To bust main.js's cache it appends a UUID comment.
- The macro passes arbitrary Rust types across `extern "C"` (`#[allow(improper_ctypes)]`). That works only because
  both sides come from one compilation.

**What to take:** the *ideas*:
- the relocation-based call graph (with `--emit-relocs` on the link);
- an explicit, typed split-point API that is a no-op off-wasm;
- a future-based loader that is woken through the table.

Its Playwright harness (`packages/playwright-tests/wasm-split-harness`) is also a good model.

### 1.2 Binaryen wasm-split, read closely

- The tool takes a manifest of named function sets, one set per secondary module.
- It rewrites primary→secondary direct calls, and **secondary→other-secondary** calls, into `call_indirect` on
  table slots (`indirectCallsToSecondaryFunctions`).
- It replaces table references with placeholders (or nulls with `--no-placeholders`).
- It exports what the secondaries need (with `-g` off, the new export names are minified: `A`, `B`, …).
- Each secondary gets active element segments that patch its functions into the primary's table when it is
  instantiated.
- Globals, tables and memory are shared through exports. An item used by exactly one secondary may be moved into it
  (`getOwner`).
- **Data segments are never moved**: memory stays in the primary.
- **Any partition is semantically valid.** A bad partition only costs size or timing. A call into an unloaded chunk
  hits a null slot (a clean trap) or a placeholder. Dioxus's approach, by contrast, depends on its call graph being
  complete.

**Verified on our module** (`splitout2/`):
- Splitting into 21 secondaries took 1.7 s.
- `wasm-opt --print` validates the primary and the tests chunk.
- The primary gained 1,865 exports. Without `-g`, imports went from 4,741 (placeholders) to 302 with
  `--no-placeholders`.

---

## 2. Measurements

### 2.1 What the current 9.25 MB is

Shallow bytes from twiggy (names excluded), grouped by the first crate in the symbol:

| Group | Bytes | % |
|---|---|---|
| craft_ui | 2.63 MB | 28.4 |
| data segments (2,224) | 1.44 MB | 15.6 |
| craft_ui_gallery | 1.24 MB | 13.4 |
| craft_planes | 1.15 MB | 12.4 |
| alloc + core (monomorphizations) | 1.26 MB | 13.6 |
| text: harfrust + skrifa + read_fonts | 0.64 MB | 7.0 |
| craft_flat + craft_scene | 0.24 MB | 2.6 |
| icu_* | ~0.11 MB | 1.2 |
| gpu: craft_ui_gpu + wgpu + js_sys | ~0.10 MB | 1.1 |

**Symbols that mention `craft_ui_gallery` anywhere**, including generic instances: 2.33 MB.
- `tests::*`: 1.02 MB
- `stories::*`: 0.49 MB
- `pages::*`: 0.46 MB
- `themes`: 0.17 MB
- `explorer`: 0.14 MB

**Data:**
- One `.rodata` segment is 380 KB. It contains Inter.ttf (122 KB, found byte for byte) among other things.
- NotoSansHebrew is embedded too (46 KB).
- The ICU baked data is spread over many segments; the likely-subtags table alone is 15 KB.

**Compression:**

| Whole module | Size |
|---|---|
| raw | 9.25 MB |
| gzip -9 | 3.14 MB |
| brotli q9 | 2.41 MB |
| brotli q11 (pub file) | **2.08 MB** |

Precompressed brotli at q11 is worth as much as all the code splitting below.

### 2.2 Splitting experiment

`partition.py`:
- seeds 21 groups by symbol name (test files, each story group, each page, themes, explorer, markdown, code editor,
  icu);
- adds functions whose direct callers all sit in one group;
- keeps exports and anything in the table in the primary;
- runs `wasm-split --multi-split --no-placeholders`, then strips names.

| Module | raw | gzip | brotli q9 |
|---|---|---|---|
| whole (before) | 9,253,455 | 3,164,239 | 2,406,524 |
| **primary** | **6,980,343** | 2,388,114 | **1,912,114** |
| c_tests | 1,052,487 | 326,712 | 245,718 |
| c_themes | 236,029 | 72,734 | 64,045 |
| c_explorer | 195,770 | 62,114 | 55,966 |
| c_pg_controls / c_st_inputs / c_pg_dashboard / c_markdown / c_st_display / c_icu | 113–152 K each | | 30–45 K each |
| 13 more chunks | 17–94 K each | | 7–27 K each |
| **sum of all modules** | 9,335,571 (+0.9%) | 3,225,827 | 2,619,746 |

**First load** is the primary plus the Dashboard chunk (the default page): about **7.12 MB raw / 1.95 MB brotli**,
which is **−23% raw / −19% brotli**.

**This is a lower bound.** The seeding is name-based, and everything referenced from the table stays in the primary.
That covers closures, trait-object methods, and all story `parts` fns, because the `Spec` statics hold them.

With real split points (§3.2), the relocation graph would also move:
- library code reachable only from a chunk, such as components used only by their story (ColorPicker, Calendar,
  Chart, Carousel, DatePicker);
- the giant per-feature `match` tables (`StoryMsg::english_marked`, 15 KB, and `StoryMsg::__parts`, 15 KB), if they
  are moved per chunk.

Estimate: **primary 5–6 MB raw (~1.4–1.6 MB brotli)**. The 3 MB budget in `build.sh` (ROADMAP §6) is out of reach for
the gallery as long as craft_ui + craft_planes + alloc/core monomorphizations (~5 MB) are needed for first paint.
Splitting doesn't fix that; mono bloat in the core does.

---

## 3. Recommendation for craft_ui

### 3.1 Mechanism

**The build pipeline (web, split profile only):**

```
cargo build --release (lto, codegen-units=1, opt-level=z, strip=debuginfo — names kept)
      RUSTFLAGS += -Clink-arg=--emit-relocs
  └─ craft-split graph   : parse reloc + linking sections of the LINKED module (wasmparser)
                           → graph over functions and data symbols
                           → roots: exports + start (main) and every split root (§3.2)
                           → main = reach(main roots) ignoring edges out of split-handle statics
                           → for every non-main function: signature = set of split roots reaching it
                           → chunk = functions with equal signature; merge small chunks (§3.4)
                           → manifest.txt (function names per chunk) + deps per chunk
  └─ wasm-bindgen --target web --keep-lld-exports (names kept)
  └─ wasm-opt -Oz -g            (whole program, before splitting: full inlining/DCE)
  └─ wasm-split --multi-split --no-placeholders --manifest manifest.txt
  └─ per module: wasm-opt --strip-debug --strip-producers (+ cheap local passes only)
  └─ add custom section "craft.build" = build id to every secondary and the primary
  └─ hash (sha256, 16 hex) → rename → write chunk manifest JSON → brotli/gzip precompress
```

**Names:** names that the whole-program `wasm-opt` inlined away simply no longer exist, and wasm-split warns and
ignores them. That only means less moves; it is never incorrect.

**Why Binaryen, and not Dioxus's walrus emitter:**
- It splits *after* whole-program optimization.
- It never duplicates functions (each function is moved, not copied).
- It never moves data.
- Any partition is semantically valid.
- It is maintained as part of Emscripten's toolchain.

**Why our own partitioner:**
- We need the dedup Dioxus left as a TODO.
- We need to understand our own split-handle statics.
- Its output is a plain text manifest that can be reviewed and diffed in CI.

### 3.2 Marking split points in our API

**The rule.** Nothing in the primary may hold a plain `fn` pointer to lazy code. That pointer becomes a table
relocation from main-reachable data, and it pulls the whole chunk into main.

Today `stories::Spec { parts: for<'b> fn(&mut rx::Ui<'b>) -> Parts<'b>, … }` lives in statics reached from
`Story::spec()`, so every story is main-reachable. The same goes for `Page::view`'s match and the explorer's
`tests::ALL`.

**A `Lazy` handle in craft_ui** (`craft_ui::lazy`):

```rust
/// Code that may live in another module of a split web build.
pub struct Lazy<F: 'static> { chunk: ChunkId, f: F }     // F = fn(...) -> ...
// declared with a macro so the splitter finds it:
craft_ui::lazy! { pub static STORY_INPUTS: fn(&mut rx::Ui<'_>, Story) -> Parts<'_> = stories::inputs::parts; }
```

- **How it is placed.** `lazy!` puts the handle in a dedicated link section, `#[link_section = ".craft_lazy"]`, or
  gives its symbol a fixed prefix (`CRAFT_LAZY_*`). The partitioner then:
  - treats the fn it points to as a **split root**, named after the static or the `chunk = "..."` argument;
  - ignores the edge from the static to the fn when computing main.

  At runtime the static still holds the fn's real table index.
  - Before the chunk is instantiated, that slot is null (`--no-placeholders`).
  - Instantiating the chunk fills the slot.
  - No import/export stubs and no `extern "C"`: the call is an ordinary Rust indirect call with the Rust ABI, because
    it is one compilation.
- **Access is gated by load state:**
  - `LAZY.get() -> Option<&F>`: `Some` once the chunk is loaded.
  - `LAZY.load() -> impl Future<Output = Result<&F, LoadError>>`.
  - Off-web, in single-module builds, and in tests, the state is always loaded, `get()` is `Some`, and `load()` is
    `Ready` on its first poll. So **no extra settle** happens in tests.
- **Chunk dependencies** (Binaryen routes calls across secondaries through the table): the loader loads a chunk's deps
  first. The deps come from the manifest. The Rust side only asks for the root chunk.
- **How it ties into the reactive layer.** The loading machinery already exists: `Ui::resource`, `Ui::loading`
  (Solid's `Loading`), `Ui::task`.
  - **A lazy view:** `rx::lazy_view(&STORY_INPUTS, fallback, |f, cx| f(cx, story))`. It is a `loading` boundary over
    `LAZY.load()`. The fallback shows only in split builds, for the first load.
  - **A lazy family:** for many values (grammars per language, fonts per script, ICU per locale), a craft_planes
    family keyed by asset/chunk id, with value `Load<T> = Pending | Ready(T) | Failed(e)`.
    - The host delivers completion as an **input event**: `craft_chunk_loaded(id, ok)` /
      `craft_asset_loaded(id, ptr, len)`.
    - The request goes out through the existing request-drain path (PLATFORM.md's `take_requests()`), not a new wasm
      import. That keeps the no_std/no-import 2D build intact.
    - Readers depend on the family entry, so arrival invalidates exactly the dependents. Examples: text runs whose
      fallback font arrived, editors waiting on a grammar.
  - **Window/app scope:** load state is per **app** (`app_local!`), not per window, because the code exists once per
    module instance.

**Natural split roots in the gallery and the libraries:**

| Split point | Kind |
|---|---|
| Component tests (`explorer` + `tests::*`) | 1 chunk, or 1 per test file group |
| Each story group (6) | Today they are files; consider one per heavy story: CodeEditor, Chart, Calendar/DatePicker, ColorPicker, Markdown |
| Each page except the startup page | |
| The theme designer | |
| Markdown engine (`craft_ui::markdown`) | Lazy behind the Markdown component |
| Code editor + highlighter | Code |
| craft_syntax | Engine as one code chunk; **tables as data assets per language** |
| craft_diff | One code chunk |
| ICU formatting for non-default locales | See §3.5 |

### 3.3 Globals, statics, allocator, wasm-bindgen

All of these stay as they are under post-link splitting:
- **Statics.** `ui_local!` statics are a `Local<T>` (`OnceCell` + init fn) in `.data`/`.bss` without std, or
  `thread_local!` with std, which on wasm32 without atomics is also a plain static. Either way they sit at fixed
  addresses in the one memory, and chunk code addresses them exactly as primary code does.
  `window_local!`/`app_local!` (`WindowKey`) and craft_planes' globals: same.
  - **Rule:** data never moves out of the primary. Binaryen guarantees this, and it avoids Dioxus's re-init hazard.
  - **Cost:** a chunk-only static's initial bytes still ship in the primary. Big ones become assets (§3.5).
- **Allocator.** One `dlmalloc` in the primary. Chunks call `__rust_alloc`/`__rust_dealloc` through primary exports.
  Memory is one exported `WebAssembly.Memory`, so `memory.grow` from anywhere is visible everywhere. wasm-bindgen's
  cached views refresh as usual.
- **Stack and runtime.** `__stack_pointer` is one exported mutable global. There is no TLS without atomics, and
  `panic=abort` stays as is.
- **Type identity.** TypeIds, vtables and monomorphizations are those of one LTO compilation, so a `Box<dyn Trait>`
  can cross chunks freely. A generic instantiated only inside a chunk lives in that chunk. One used by two chunks
  lives in their shared chunk (or main). It is never duplicated.
- **wasm-bindgen.**
  - It runs **before** splitting. Its describe functions and shims are resolved, and its exports stay in the primary
    (exports are never moved: the partitioner treats them as main roots).
  - Chunk code reaches JS imports through the primary.
  - Closures created in a chunk and handed to JS work too: their invoke shim is a primary export, or a thunk once
    moved, and it can only be called after the chunk created the closure.
  - `craft-canvas.js`'s `instantiateModule` already builds its own instance. Its import resolver must learn the
    chunk loader:
    - imports from `primary` resolve to the primary's exports;
    - it should stop throwing on unknown import namespaces only for those.
- **Threads.** If craft_ui later uses wasm threads (shared memory, a worker per renderer), every worker instance must
  instantiate the same chunks before calling them. Keep a per-instance loaded-set and broadcast chunk loads. Not needed
  today.

### 3.4 Chunk graph and granularity

- **Assignment.** A function's *signature* is the set of split roots that reach it.
  - Functions with an empty signature that main reaches → primary.
  - Identical signatures → one chunk.
  - Signature `{a}` → a's own chunk.
  - Signature `{a,b,…}` → a shared chunk, which every member depends on.

  This is webpack's SplitChunks idea and gives zero duplication.
- **Merging:**
  - Merge a shared chunk below ~30 KB brotli into the primary if its roots are likely early, else into its largest
    dependent.
  - Merge leaf chunks below ~15 KB brotli into their group's chunk.
  - **Target:** 10–30 chunks for the gallery and **≥ 100–150 KB raw** per code chunk. The reasons:
    - V8 caches compiled wasm only for modules above a size threshold (128 KB per the V8 code-caching post
      *(unverified for 2026)*).
    - Each module has instantiation and import-resolution overhead: thousands of name lookups for a chunk importing
      many primary exports.
    - Per-request overhead on HTTP/2/3 is small, but it isn't zero.
- **Invalidation on rebuild:**

  | File | Changes when | Practical reuse across releases |
  |---|---|---|
  | primary + all code chunks | any code change: table slots, data addresses, minified export names `A`,`B`… and function indices all shift | none: every release re-downloads all code that is used. Unchanged sources rebuild bit-identical only with a reproducible build (same toolchain, `--remap-path-prefix`) |
  | glue JS | wasm-bindgen output changes | low |
  | font assets | font file changes | ~always reused |
  | ICU blobs | ICU upgrade / locale set change | high |
  | grammar tables | that grammar changes | high, per language |
  | index.html / manifest | every release | n/a (mutable, tiny) |

  So the cross-release cache win comes **only** from data assets. That is the main reason to do data first.

### 3.5 Data chunks: bytes, not code

**An `Asset` API** in craft_ui: `asset!("fonts/NotoSansHebrew.ttf")` → `AssetId`, plus
`assets::get(id) -> Load<&'static [u8]>`.
- **Native, tests and the default web build:** `include_bytes!`, always `Ready`.
- **Split web build:** a manifest entry `"font/noto-sans-hebrew": "a/NotoSansHebrew.3f9c…e1.ttf"`.
  1. The host fetches the bytes.
  2. It asks wasm for a buffer (`craft_asset_buffer(len) -> ptr`) and copies them in.
  3. It sends `craft_asset_loaded(id)`.

  The bytes are leaked as `&'static`, or owned by the asset family if eviction ever matters.

**Per asset:**
- **Inter (122 KB):** it is needed for first paint, so moving it saves no first-load bytes. It does make it
  independently cacheable and lets it download in parallel with the wasm (`<link rel=preload as=fetch crossorigin>`).
  Do it once the API exists.
- **Noto Sans Hebrew (46 KB):** load on demand.
  - When shaping meets a script with no loaded face, request the fallback face and lay out with tofu or Inter in the
    meantime (the equivalent of `font-display: swap`).
  - When it arrives, the text-system family invalidates affected runs.
  - Or preload it when the locale is `he`.
- **ICU:**
  - Keep baked data for the default locale(s) in the primary.
  - Other locales could become postcard blobs read by `icu_provider_blob`. That adds a blob-provider code cost to
    weigh against the data saved, which is likely small here: ICU is about 1% of the module.
  - Priority: low. Measure the ICU data segments precisely first; `segs.py` plus ICU symbol names.
- **craft_syntax grammar tables:** design them as data from day one.
  - A versioned binary format, read zero-copy.
  - One asset per language, with a content hash.
  - The parser engine stays code (primary or editor chunk). Only per-language *external scanner code*, if any, would
    be a code chunk.
  - This is where data chunks pay most: tree-sitter-style tables are typically 50 KB–1 MB per language.
- **Test sources embedded for the explorer** (`include_str!` in `gallery/build.rs`): make them an asset of the tests
  chunk.

### 3.6 Manifest and naming

- **Naming:**
  - Hashed files: `<name>.<sha256-16hex>.<ext>`, under `_/` (code) and `a/` (assets). Examples:
    `_/app.9c1e…44.wasm`, `_/c.st_inputs.41aa…07.wasm`, `_/glue.77de…10.js`, `a/Inter.08f2…9b.ttf`.
  - The hash is taken over the **final, uncompressed** bytes. The `.br`/`.gz` variants share the name, plus a
    suffix for the origin's lookup.
- **The manifest is generated by the build and inlined into `index.html`**, the single mutable file, which
  `artifact.sh` already assembles:

  ```json
  {"build":"2026-12-17.9c1e44","base":"_/app.9c1e….wasm","glue":"_/glue.77de….js",
   "chunks":{"st_inputs":{"url":"_/c.st_inputs.41aa….wasm","deps":["shared.3"],"bytes":141423}, …},
   "assets":{"font/inter":"a/Inter.08f2….ttf", …},
   "precache":["base","glue","font/inter"]}
  ```

  - The Rust side knows chunks by stable ids (`ChunkId`, generated as an enum or `u16` by the build). Only JS maps ids
    to URLs.
  - A copy, `_/manifest.<build>.json`, is written for the service worker, immutable and hashed.
- **Never mixing builds:**
  - Each page has exactly one manifest.
  - Every URL is immutable and content-addressed.
  - The loader also checks `WebAssembly.Module.customSections(m, "craft.build")` against the manifest's `build`
    **before instantiating**.

  Binaryen secondaries import primary items by short names (`A`, `B`, …). A chunk from another build can therefore
  link *successfully* and corrupt memory silently. The check costs nothing and turns that into a clean error.
- **Keep old hashed files on the origin** for at least 3 releases or 30 days: a tab open on build N may lazily ask
  for a chunk of N hours later. Deploys add files; a separate GC job deletes old ones.

### 3.7 Service worker, Bswup rules (PLATFORM.md §4.7)

- **Caches:** `craft-<build>` (versioned) and `craft-assets` (content-addressed assets, shared across builds, pruned
  by reference from live manifests). The asset cache is what gives cross-release reuse.
- **Install:**
  - In `waitUntil`, fetch `manifest.<build>.json` and precache `precache` (base wasm, glue, Inter, index.html).
  - Retry transient failures with backoff and jitter; never retry 404 or a hash mismatch.
  - Fire `updateReady` only once all of it is staged.
- **Fetch:**
  - Hashed URLs: **cache-first** (check `craft-<build>`, then `craft-assets`), then network. Put the result in the
    right cache, keeping the `Content-Type: application/wasm` header so `compileStreaming` works from the cached
    `Response`.
  - Navigation: serve the cached shell of the active build; check for updates on load and on `visibilitychange`.
- **After activation, when idle:** optionally prefetch the remaining chunks of the active build into `craft-<build>`,
  at low priority, so the app works fully offline after a minute. Gallery total: ~2.6 MB brotli. This is an option;
  the default for big apps is on demand.
- **Update:**
  - Prompt, then reload. Accepting runs `skipWaiting`, and `controllerchange` reloads **all** tabs.
  - `activate` deletes `craft-*` caches other than the new one.
  - Invariant: no tab runs build N once N+1 is active.
  - A tab that declines keeps N, and N+1 stays *waiting*, so N's cache is intact.
- **A lazy chunk fails to load** (offline and not cached, or deleted on origin): `Lazy::load` → `Err`, and the UI
  shows "This part needs a connection / an update — Reload". It must never trap.
- **Without a SW** (artifact host, first visit, kill switch): the loader fetches the same URLs directly. The
  watchdog/boot-from-network rule is unchanged.
- **Registration:** `updateViaCache:'none'`; `sw.js` is never cached and gets `no-cache`. Ship the kill-switch worker
  first.

### 3.8 HTTP / CDN

| File | Headers |
|---|---|
| `index.html`, `sw.js`, unhashed `manifest.webmanifest` | `Cache-Control: no-cache` (ETag revalidation). **No** `stale-while-revalidate` on HTML: the SW is the update arbiter, and SWR would show build N while N+1 is half-known |
| hashed `_/*`, `a/*` | `Cache-Control: public, max-age=31536000, immutable`; `Content-Type: application/wasm` for `.wasm` (required for streaming compile); `Content-Encoding: br` from precompressed `.br` (q11), gzip fallback, `Vary: Accept-Encoding` |
| CDN | Never purge hashed paths. Purge (or short-TTL) only `index.html`/`sw.js` on deploy. No `?v=` query versioning |

**Loading hints:**
- `<link rel="preload" href="_/app.<h>.wasm" as="fetch" crossorigin>` and a preload for Inter. `crossorigin` must
  match the `fetch()` credentials mode, or the preload is wasted.
- `modulepreload` for the glue if it is separate.
- Prefetch the probable next chunks (`<link rel=prefetch>` or idle `fetch`), for example the chunk of a hovered
  sidebar link.

**Compiling:** use `WebAssembly.compileStreaming(fetch(url))` for the primary and every chunk; `makeLoad` in Dioxus
does the same. Compile the primary while fetching, then compile chunks in parallel with their deps.

**V8 code caching:**
- It works for streamed responses, including those from the Cache API, and only for modules above the size threshold
  *(unverified exact rules)*.
- This is another reason not to make chunks tiny.

### 3.9 The artifact host

- `publish_files` takes up to 256 files with folders, so hashed `_/` and `a/` paths are fine.
- `artifact.sh` already inlines glue + host into `index.html`. It would additionally inline the loader and the
  manifest, and the chunk files are published beside it.
- **Relative URLs only:** the manifest's URLs resolve against `import.meta.url` of the inline module, which is
  the document URL. That is another reason not to reuse Dioxus's absolute `/assets/` paths.
- **Unknown:** whether the host lets us set cache or encoding headers, and whether a service worker can register
  there (artifact pages may be sandboxed or cross-origin). The design degrades gracefully: without a SW, it simply
  fetches.
- **Budget:** 21 chunks plus a few assets is well under 256 files.

### 3.10 Test strategy

1. **The single-module build stays the default** for `cargo test`, the headless harness, desktop and `build.sh`.
   - `Lazy`/`Asset` are always `Ready`.
   - The split pipeline is a separate script, `build.sh --split`, which runs the extra steps.
   - Desktop never splits.
2. **A headless `split-sim` mode.** The harness's test platform can make chunk and asset loads complete after N
   virtual ms, or fail. This uses the deterministic UI clock already in `tasks.rs`. It tests:
   - fallbacks and error states (`loading`/`catch` boundaries);
   - family invalidation on arrival, e.g. a Hebrew run relaid out after its font lands.

   No browser is needed.
3. **craft-split unit tests** on a small fixture crate, like Dioxus's harness:
   - every function sits in exactly one module;
   - nothing reachable only from split roots stays in the primary;
   - no chunk depends on a chunk it doesn't list;
   - all outputs validate (`wasm-tools validate`).

   Diff the manifest and the chunk size table in CI, like Butil's interop manifest.
4. **A Playwright split smoke test:**
   - Build `--split`, serve it with `serve.mjs` taught hashed paths and immutable headers, and check:
     - first load requests only the primary, the glue, Inter and the startup chunk;
     - visiting each page and story group fetches exactly its chunk(s), with no traps or console errors;
     - running the component tests from the explorer loads the tests chunk.
   - **Update flow:** with build N open, deploy N+1, then open a never-visited story in the N tab. N's retained
     chunk loads and works. Accept the update, and all tabs reload to N+1.
   - **Mismatch guard:** point N's manifest at N+1's chunk. The loader refuses with the build-id error UI and
     nothing is instantiated.
   - **Offline:** after the idle prefetch, go offline and visit every page.
5. **A size budget** in CI on the primary's brotli size and on each chunk, using the twiggy grouping (`agg.py`).

### 3.11 Splitting along the domain model: pure kernels

The split points in §3.2 come from the UI (a page, a story, a component). Many of the expensive parts
are not UI at all: they are pure functions over craft_planes data, such as parsing, diffing, highlighting,
text shaping and search. Splitting can follow that domain model in two tiers.

**Tier A: the planes graph picks the partition (same module, same memory).**
- Each family, rule and component is a node in the planes dependency graph. The partition tool reads that
  graph (exported by a build feature) instead of guessing from the call graph. A rule and the functions it
  alone reaches move into the chunk of the page that first reads it.
- A rule whose chunk has not loaded yet returns `Pending`, the same value an async load returns (§3.2,
  COLLECTIONS.md Phase 6). Nothing new for components: a pending rule already renders a placeholder.
- This is Binaryen `--multi-split` with a better partition. It shares the main memory and allocator, so it
  only works within one build: chunks are not reusable across builds.

**Tier B: pure kernels as standalone wasm modules (own memory, versioned ABI).**
- A kernel is a crate with no UI dependency, no globals and no allocator shared with the app. It exports
  one entry point that takes bytes and returns bytes:
  `fn call(op: u32, input: &[u8]) -> Vec<u8>`, with input and output in a fixed, versioned encoding.
- Because it shares nothing with the app, a kernel is its own `cdylib`, built once and hashed by its own
  source. It is reused across app builds until the kernel itself changes: the CDN and the service worker
  keep it while the app updates around it (§3.7).
- It is isolated: a kernel can't corrupt the app's heap, and it can run in a Web Worker with no change.
  That gives real parallelism on the web for craft_syntax's parallel parse.
- On native, the same kernel is an ordinary function call. The ABI only exists on the web.
- The cost is copying input and output. That suits coarse operations (parse a file, diff two texts,
  shape a paragraph), not per-node calls. Incremental work keeps its state inside the kernel's memory
  between calls, addressed by a handle, so a keystroke sends only the edit.

**First kernels.**
- **craft_syntax:** parse, reparse after an edit, query. Grammar tables are data chunks (§3.5) that the
  kernel loads; each language is its own table, so `langs::by_name` no longer links all of them into the
  app (the integration grew the main module by 1.9 MB, mostly for this).
- **craft_diff:** line diff, structural diff (which calls the syntax kernel through the app, not
  directly, so each stays independent).

**Declaring an op.** One macro per operation keeps the three faces in step:
```rust
#[op(kernel = "syntax", version = 1)]
pub fn reparse(tree: TreeHandle, edit: Edit) -> Changes { .. }
```
- Native: a plain function.
- Web, in the app: a stub that encodes the arguments, calls the kernel (inline or in a worker) and
  returns a `Pending` rule value until the reply arrives as an input event (PLATFORM.md §2).
- Web, in the kernel: the decoder and dispatch entry.
- The ABI version is in the kernel's manifest entry. A mismatch is the same build-id error as §3.6.

**What stays out.** Anything that reads families directly, renders, or needs the app's allocator stays in
Tier A. A kernel receives values, never handles into the app's graph.

---

## 4. Phased plan, smallest first

**Phase 0: hygiene, no splitting (days).**
- Content-hashed file names plus the inlined manifest.
- Immutable/no-cache headers in `serve.mjs`.
- Brotli q11 precompression (−78% transfer on its own).
- Twiggy-group budgets in CI.
- Decide whether the published gallery ships `component-tests` at all: 1.05 MB of code.

**Phase 1: Asset API plus data chunks.**
- `asset!`/`Load<T>`, delivered as input events.
- Noto Sans Hebrew on demand, Inter as a parallel preload, explorer test sources as an asset.
- Design craft_syntax tables as assets before they land.
- Tests unchanged (single-module default) plus `split-sim`.

**Phase 2: the service worker** per PLATFORM.md §4.7, built on the manifest.
- Kill switch first.
- `craft-<build>` and `craft-assets` caches.
- Prompt-reload, then all tabs reload.

**Phase 3: code splitting v1.**
- `craft-split` (reloc graph → manifest), Binaryen multi-split, loader in `craft-canvas.js`, and the `lazy!`/`Lazy`
  handle.
- **First split: the component tests + explorer**, one chunk at ~1.25 MB raw. It has the biggest payoff, and its
  only split root is the explorer's Tests card.
- Playwright smoke test.

**Phase 4: more split points.**
- Story groups, non-startup pages, the theme designer, Markdown, the code editor.
- Restructure `Spec.parts`, `Page::view` and the `StoryMsg` tables so the primary holds only metadata.
- Signature-based chunk dedup and merge heuristics; prefetch on hover.

**Phase 5: libraries, as pure kernels (§3.11).** First the `#[op]` macro and the bytes-in/bytes-out ABI, then craft_syntax engine (code) plus grammars (data), craft_diff, and ICU for non-default locales
if it is measurably worth it.

**Phase 6, optional and probably never:** profile-guided "startup set" splitting à la Emscripten. Any function not
seen at startup would go to a deferred chunk loaded right after first paint. It needs a guarantee that nothing calls
into it before it loads; that takes sync loading or JSPI, neither of which we want to depend on.

---

## 5. What not to do

- **Don't build features as separate cdylibs or dynamically linked side modules.** Each would get its own allocator,
  its own `ui_local!`/`app_local!` statics, its own TypeIds and its own copy of core, alloc and craft_ui
  monomorphizations. The reactive globals silently split in two. And Rust can't do it on `wasm32-unknown-unknown`
  anyway.
- **Don't use the component model for UI code.** It is shared-nothing, copies every call, and duplicates the core.
  At most, use it for an isolated worker service.
- **Don't adopt Dioxus `wasm-split` as-is.**
  - Shared code is duplicated: its dedup chunk is never filled.
  - It re-initializes duplicated data symbols.
  - It passes non-FFI types over `extern "C"`.
  - Its `/assets/` URLs are absolute.
  - It needs names and debug info, and it optimizes each piece only after splitting.

  Take its ideas, not its emitter.
- **Don't move data into code chunks.** Make big static data assets instead, so statics keep one home and assets keep
  their cache across releases.
- **Don't put `fn` pointers to lazy code in primary statics or giant `match`es.** Code like `Spec.parts`,
  `Page::view`, `tests::ALL` and the per-feature message tables pins the whole chunk into main. Hold `Lazy` handles,
  and keep metadata separate from behavior.
- **Don't split per component or per story into tiny chunks** (< ~100 KB raw). They lose V8 code caching and pay
  instantiation and import-resolution overhead per module. Group by story group or feature, and let the signature
  dedup make the shared chunks.
- **Don't rely on placeholders or synchronous loading** (Emscripten-style) or JSPI. All lazy entry is behind an
  explicit `load().await`. A null table slot traps cleanly if that rule is broken, and the Playwright suite catches it.
- **Don't let a running page see two builds:**
  - no unhashed chunk names;
  - no `?v=` cache busting;
  - no shared mutable `manifest.json` fetched at runtime;
  - no deleting old chunks at deploy;
  - no `stale-while-revalidate` on HTML.
- **Don't purge the CDN for hashed files.** Purge only `index.html`/`sw.js`.
- **Don't make tests, desktop or the default `build.sh` depend on splitting.** Splitting is a web packaging step over
  one normal build.
- **Don't expect code splitting to shrink update downloads.** Every release changes every code chunk; only data
  assets carry over. Brotli and fewer monomorphizations in the core matter more for the 3 MB budget than any split.
