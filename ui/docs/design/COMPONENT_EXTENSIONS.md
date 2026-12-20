# Trying the new Craft components

Open **Examples** in the gallery sidebar. The nine pages below cover the 18 items in the component comparison. Change the language in Settings to try Spanish, Arabic (right to left), or Japanese. All example code lives in `ui/gallery/src/pages`. Component APIs are in `craft_ui::rx::components`.

| Gallery page | What to try | Source |
| --- | --- | --- |
| Password & inline edit | Enter a fictional password, reveal it and try copying. Rename a profile or a file. Escape cancels a draft. Enter saves it. Try giving two files the same name. | [secure.rs](../../gallery/src/pages/secure.rs) |
| File upload | Choose or drop text files or images. Try cancellation, failure and retry with a sample. The example keeps the bytes on the device. | [files.rs](../../gallery/src/pages/files.rs) |
| Interactive charts | Tap a point or use arrows to read values. Try Shift with arrows to select a range, Enter to zoom, Page Up or Page Down to pan and 0 to reset. Compare the table with the graph. | [series.rs](../../gallery/src/pages/series.rs) |
| Data grid | Edit with Enter, Escape and Tab. Pin or reorder columns, resize and restore the layout. Select rows to apply tab-separated edits or copy a CSV. Check column placement in Arabic. | [grid.rs](../../gallery/src/pages/grid.rs) |
| Dock & preview | Split a pane, activate a grip to move a tab, close a tab, save and restore. Open an image, zoom and pan. Try loading and failure, then dismiss and check focus. | [workspace.rs](../../gallery/src/pages/workspace.rs) |
| Tree, mentions & transfer | Search the tree and check a branch. Try @ and #, arrow through suggestions and undo the insertion. Move reviewers between lists. | [pickers.rs](../../gallery/src/pages/pickers.rs) |
| Periods & navigation | Choose a week, month, quarter or year and pick any day in it. Start the tour, skip back or dismiss with Escape. Compare tabs for content with links to destinations. | [patterns.rs](../../gallery/src/pages/patterns.rs) |
| Virtual layouts | Scroll the waterfall and the million-cell grid on both axes. Focus either list and use Home or End to jump. | [tiles.rs](../../gallery/src/pages/tiles.rs) |
| Rich text | Select and format a passage. Paste Markdown with emphasis and links, toggle bullet prefixes, then undo and redo. | [rich.rs](../../gallery/src/pages/rich.rs) |

## Choosing an API

Use the shared text field to keep editing, composition and host behavior consistent. The examples below assume a Craft UI scope named `cx`, the prelude, component imports and an application message enum `M`.

```rust
let password = cx.input(String::new());
let visible = cx.input(false);
let field = TextInput::new(password)
    .new_password()
    .label(M::Password)
    .revealed(move |cx| cx[visible]);
let toggle = Button::new(M::Show)
    .pressed(move |cx| cx[visible])
    .on_click(move |cx| cx[visible] = !cx[visible]);
```

Use `.password()` for an existing credential. Keep the bound string out of application logs and persistent view state. The UI masks accessibility values and suppresses clipboard copying. A revealed value is still visible to anyone looking at the screen.

```rust
let period = cx.input(Period::Quarter.empty());
let picker = DatePicker::new(period).label(M::Range).placeholder(M::Pick);
```

Use `Period::Week(None)` for local week starts, or provide a fixed weekday. Bounds include both endpoints. Disabled dates and date limits apply across the entire period. The reporting units use the Gregorian calendar.

```rust
let editor = RichEditor::new(cx, RichDocument::plain(String::new()));
let field = editor.field(M::Notes, 6);
let bold = Button::new(M::Bold)
    .disabled(move |cx| editor.selection(cx).is_empty())
    .on_click(move |cx| { editor.toggle(cx, RichMark::Bold); });
```

Rich text uses UTF-8 positions, the ordinary multiline input and styled spans. Clipboard formatting uses Markdown. Bullet lists are editable text prefixes. The document API also accepts a formatted fragment through `paste`. Use a code editor for very large source files.

## Application responsibilities

- **File access.** Use `FileOptions` to constrain selection and `FileHandle::read_range` for bounded reads. Supply an upload callback to `Upload`. Validate content, size and authorization again at the receiving service.
- **Data access.** Provide stable column identifiers. Store `ColumnLayout::encode()` and `DockLayout::save()` in application preferences for cross-session persistence. Gallery snapshots live in memory. Check permissions for every field passed to `GridExport` and `GridPaste`. Explicitly choose how to handle unloaded records. Enforce access again when writing to a server.
- **Images.** The app owns image handles, loading and release. Pass `PreviewImage::Loading`, `Ready` or `Failed` and a meaningful localized description for each image.
- **Layout.** Use the existing measured virtual list for one column. Implement `VirtualLayout` for custom geometry with stable tile positions, extent and visible tiles in reading order. Provide the host's bottom safe-area inset in logical pixels to the navigation helpers.
- **Language.** Use typed messages for control names, instructions, validation and status. The gallery passes sample record values through message arguments so the identity-locale suite can verify their origin. Preserve user input across locale changes.

## Verification

The framework tests are `secure`, `files`, `series`, `grid`, `dock`, `pickers`, `patterns` and `rich` under `ui/tests`. Gallery tests exercise the shell, page navigation, accessibility tree, focus order, themes, contrast and localized rendering. Use `./craft i18n check` in `ui/gallery` after editing catalogs.

For a release, test real password-manager autofill, native file dialogs, touch, and screen-reader speech on the target operating systems. Harness assertions cover reported values and focus behavior, while the OS and assistive technology determine what users hear.
