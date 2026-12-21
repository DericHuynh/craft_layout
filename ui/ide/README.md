# Craft IDE

A native Craft workspace for local projects. Its project panel, keyboard navigation, editor splits and bottom dock follow [Zed’s editor workflows](https://zed.dev/docs/getting-started). Craft renders the UI with wgpu and caches glyph coverage from its Scanline Sweeper. The VS Code integration uses [RSCode’s extension host](https://github.com/rokartur/rscode/blob/v1.151.0.4/docs/extension-host.md) and [VSIX profile](https://github.com/rokartur/rscode/blob/v1.151.0.4/docs/extensions.md).

## Start

For the Linux x86-64 preview, unpack the archive in a writable folder and run `./craft-ide /path/to/project`. An individual file opens with its containing directory as the project. With no argument Craft opens the current directory. This is a development build requiring glibc 2.39 or newer, a graphical desktop and a wgpu-compatible graphics driver.

To build from the Craft repository, use the pinned Rust toolchain, a C/C++ compiler and Git. Run Cargo from this directory so it picks up the local Cargo configuration.

```sh
cd ui/ide
cargo run --locked --release -- /path/to/project
```

The first build fetches RSCode and can use several GB. Cargo pins the Rust bridge to RSCode v1.151.0.4. The build reads [VS Code 1.151.0’s extension proposals](https://github.com/microsoft/vscode/blob/1.151.0/src/vs/platform/extensions/common/extensionsApiProposals.ts) from `vendor/vscode`. The upstream MIT license is included there. Running the editor does not require an extension runtime.

## Work in a project

| Keys | Action |
|---|---|
| Ctrl Shift P or F1 | Search commands, including enabled extensions |
| Ctrl O / Ctrl P / Ctrl N | Open a project in another window, find a file, create a file |
| Ctrl S / Ctrl Shift S / Ctrl W | Save, save all, close tab |
| Ctrl Tab / Ctrl Shift Tab | Cycle tabs |
| Alt Left / Alt Right | Move through file history |
| Ctrl B / Ctrl \\ | Toggle the project panel or a right split |
| Ctrl G / Ctrl Shift O | Jump to line and optional column, find a symbol |
| Ctrl F / Ctrl Shift F | Find and replace locally, search the project |
| Ctrl Shift G | Inspect Git changes, diff, stage or unstage files, commit staged changes |
| Ctrl + backtick | Toggle the interactive shell |
| Ctrl Shift B / Ctrl Shift M | Check saved Rust files, open Problems |
| F5 | Send `cargo run` to the terminal |
| Ctrl Space | Complete a word or insert a snippet |
| F12 / F2 | Go to definition, show Rust type information |
| Ctrl Shift I | Format Rust using rustfmt or another language using an enabled extension |
| Ctrl Shift X | Manage VSIX packages and extension trust |

Use a path such as `src/bin/example.rs` in New file. Saving creates any missing parent directories. The editor reads regular UTF-8 files up to 32 MiB and rejects symlink components below the project root. Save checks for external changes. If the file changed on disk, use **Save a copy** or **Reload** from the palette. Project search is case sensitive, includes open buffers and returns up to 300 matching lines. The terminal uses a PTY with a plain text display.

Git and the Rust tools run from PATH. Start **Rust · start or stop rust-analyzer** from the palette for Rust definition lookup, hover and simple completion. Craft sends open Rust buffers to the server when you query it. Without the server, symbol navigation uses a local outline. Cargo and shell commands can execute project code. Use them only in trusted projects.

## VS Code extensions

The extension host runs in a separate process with your account’s permissions. Extensions and their project dependencies can read files, run programs and access the network. Review each package and the project before enabling anything. Enabling applies to all installed packages in the current window. A new window starts disabled. Use an absolute `CRAFT_IDE_DATA` path to isolate profiles. The default profile is `~/.craft-ide`.

### Install the optional host

From the Linux preview folder, run the following once.

```sh
./install-runtime-linux-x64.sh
```

The script downloads [RSCode 1.151.0.4](https://github.com/rokartur/rscode/releases/tag/v1.151.0.4) with curl, verifies its SHA-256, and extracts the app resources and Bun with dpkg-deb. It needs no root permissions. It creates a link to Bun next to the packaged executable. To install offline, pass the matching .deb file as the only argument.

For a source build, after running the installer in this directory, set the following in the shell used to launch Cargo.

```sh
export PATH="${CRAFT_IDE_DATA:-$HOME/.craft-ide}/rscode-1.151.0.4/bin:$PATH"
export CRAFT_EXT_RUNTIME=bun
```

To reuse an existing RSCode installation set `CRAFT_EXT_HOST` to the absolute path of its `resources/app` directory containing `out-exthost/bootstrap-exthost.js`. Craft also checks the profile, the Linux system installation and the macOS application bundle. It uses Bun next to the executable when available, otherwise Node on PATH. Set `CRAFT_EXT_RUNTIME=bun` or `node` explicitly to override it. Node 22.12+ works for the tested commands. The RSCode Linux distribution omits Node’s optional native watchdog module, which can log a warning. Use its bundled Bun for the tested default configuration.

### Try a package

Use **Ctrl Shift X → Install VSIX** or the CLI in the preview folder.

```sh
./craft-ide --install-extension /path/to/package.vsix
./craft-ide --list-extensions
./craft-ide /path/to/project
# After closing the window
./craft-ide --uninstall-extension Tyriar.sort-lines
```

Choose **Enable for this project…** and review the list before confirming.

* With [Sort Lines 1.12.0](https://open-vsx.org/extension/Tyriar/sort-lines), select several lines, open the palette and run **Sort lines (natural)**. Ctrl Z undoes the edit.
* With [Prettier 12.4.0](https://open-vsx.org/extension/esbenp/prettier-vscode), open a JavaScript file and press Ctrl Shift I. This calls a registered VS Code document formatting provider. If several providers match, Craft chooses the last registration.

The host receives an active document snapshot with the current selection for each request. Craft supports contributed commands without arguments, editor edits using UTF-16 ranges, basic messages, document formatting and simple JSON/JSONC snippets. Snippet defaults expand as plain text. Craft rejects an edit if the source changed while the extension was running.

Compatibility is partial. Continuous document synchronization, cross-file workspace edits, extension views, custom editors, webviews, debugger integration, theme contributions and the Marketplace UI are outside this preview. Extensions requiring those APIs may appear in the palette and fail to run. There is no remote workspace or collaboration service.

## Test

Run `cargo test --locked` from `ui/ide`. Set `CRAFT_SHOTS` to an existing directory to capture Craft harness SVGs. The additional integration tests run real third-party code. To reproduce them with the packages above, install the host first, set the runtime as described above and install rust-analyzer on PATH. Use a clean test profile.

```sh
export CRAFT_EXT_HOST="${CRAFT_IDE_DATA:-$HOME/.craft-ide}/rscode-1.151.0.4"
export CRAFT_IDE_DATA="$(mktemp -d)"
export CRAFT_TEST_VSIX="$CRAFT_IDE_DATA/sort.vsix"
export CRAFT_TEST_PRETTIER="$CRAFT_IDE_DATA/prettier.vsix"
curl -fLsS https://open-vsx.org/api/Tyriar/sort-lines/1.12.0/file/Tyriar.sort-lines-1.12.0.vsix -o "$CRAFT_TEST_VSIX"
curl -fLsS https://open-vsx.org/api/esbenp/prettier-vscode/12.4.0/file/esbenp.prettier-vscode-12.4.0.vsix -o "$CRAFT_TEST_PRETTIER"
echo "feecf004b40c9a9e73ba81347d61b69bb231f24df72d01b6b9a17435542deec9  $CRAFT_TEST_VSIX" | sha256sum -c - || exit 1
echo "fb730ea4306d09cdc0a3aaa9e9baae28058cc97a4fbfce8b056b377a0639a9fe  $CRAFT_TEST_PRETTIER" | sha256sum -c - || exit 1
cargo run --locked -- --install-extension "$CRAFT_TEST_VSIX"
cargo run --locked -- --install-extension "$CRAFT_TEST_PRETTIER"
cargo test --locked -- --ignored --test-threads=1
```

## State and benchmarks

The [model binding guide](../SCOPED_VIEWS.md#structured-models-and-two-way-bindings) covers the public APIs. The [workspace](src/main.rs) keeps tab order separate from keyed document state. Its pane models own their caret, selection anchor, scroll row and replacement slots. [The editor view](src/view.rs) passes these handles straight to the controls. The window owns focus handles, terminal processes, extension hosts and language servers. A document close removes both keyed entries.

Run the [IDE benchmarks](src/bench.rs) in release mode from `ui/ide`. Each test warms up four times, then measures 31 fresh 1160 × 760 workspaces with a 2,000-line Rust file. Use an empty extension profile and run the tests serially.

```sh
export CRAFT_THREADS=1 CRAFT_IDE_DATA="$(mktemp -d)"
cargo test --locked --release --features bench-ide bench::workspace_ -- --ignored --nocapture --test-threads=1
```

- `workspace_workflow` preserves the original harness workflow, including inspector metadata. Each `sample` row reports round, action, elapsed nanoseconds through layout and UI-thread allocation requests. The palette action includes opening, filtering and dismissing it.
- `workspace_frames` disables inspector metadata and requests a CPU frame after each action, including each palette step. Each `frame` row reports round, action, input through layout in nanoseconds, **total** nanoseconds including frame generation, and UI-thread allocation requests. The total includes the input time. Linux also emits a `cpu` row with the round, action and UI-thread CPU nanoseconds measured around the same interval. Neither benchmark includes a native window, GPU submission or presentation.
- Run `bench::git_session` in place of `bench::workspace_` for the same interactions in one long-lived Git window after the first status update. Each reset closes the split and Markdown tab and undoes the edit outside the measured intervals.
- For a separate diagnostic run, prefix the command with `CRAFT_BENCH_STAGES=1`. Each `stage` row gives the round, action, stage name, total milliseconds or counter value, and call count. Stages overlap and tracing adds overhead.

To measure shared component mounts separately, run the following from `ui/ide`.

```sh
cd ..
CRAFT_THREADS=1 cargo run --locked --release --example bench_component_mount -- 51
```

### Native frame timing

Run `CRAFT_TRACE_FRAMES=1 cargo run --locked --release -- /path/to/project`
from `ui/ide` to measure input handling, frame preparation, surface acquisition,
submission, GPU completion and queue presentation. The [frame diagnostics
reference](../COMPOSITOR.md#15-native-presentation-and-diagnostics) lists the
CSV fields. This mode waits for GPU completion and includes the glyph cache
counters. For end-to-end measurements, unset the flag and time the visible
change independently.
