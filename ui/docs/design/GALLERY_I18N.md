# Adding a language to Craft

## Gallery workflow

Run these commands from `ui/gallery`. The example uses French. The gallery already includes English, Spanish, Arabic and Japanese.

```sh
./craft i18n add fr
./craft i18n diff fr
./craft i18n preview fr StoryMsg::SaveChanges
./craft i18n check fr
```

The first command creates `locales/fr.txt` and refuses to overwrite it. The [gallery build](../../gallery/build.rs) discovers the file, registers it in the picker and includes it in the render tests. Use canonical BCP 47 filenames such as `fr-CA.txt`. Add an optional first line such as `# language Français` for the picker. Without it a new language uses its tag. Translators can work on the file and preview changes without editing Rust.

- Replace each English seed. Remove its TODO if the translation is intentionally identical. Keep the source stamp and any placeholders. Entries can reorder arguments.
- Preview runs the gallery's web renderer at phone and desktop widths. Open the printed HTML path for paired screenshots. The message key is optional. An unfinished file can be previewed. A failed render can leave a partial index.
- Check the file before shipping. Diagnostics include the file, line and key for entry errors. A new script may need another bundled font. The checker compares the characters with the gallery's shipped fonts.
- Use `./craft i18n extract` for the current English reference with notes, fields and source stamps. Use `./craft i18n check` to check all translations. Each stamp identifies the English source the entry was written against. After reviewing changed copy, remove that entry's outdated stamp and run `./craft i18n stamp fr`. Existing stamps are preserved. Stamps track source changes and do not certify translation quality.

## Reviewing a translation

Run `./craft i18n diff ja` to compare the English each entry was translated against with today’s English and the Japanese translation. The offline report defaults to entries needing review when there are any. It distinguishes changed, missing, removed, unstamped and pending messages. Use the search field to look up a key or text in either language. A missing historical record is shown as unavailable.

The shared `locales/source.history` stores escaped English by fully qualified key and source stamp. Commit it with the catalogs. The add and stamp commands append new versions without replacing earlier ones. This lets each locale move at its own pace. It is excluded from the app’s bundled catalogs. The starting snapshot covers the current catalog. It cannot reconstruct older versions from a stamp alone.

For visual context, run `./craft i18n preview ja StoryMsg::SaveChanges`. The same comparison is included with the renders. The view selector lists only captured scenes for that key. Solid boxes mark text and dashed boxes mark controls named by the message. The original screenshots are available under **Browse all views**. Screenshots reflect the gallery's predefined states. A key in a closed popup, a custom drawing, a string assembled without a typed message, or a scrolled-out row may have no captured location. In that case the report renders a standalone template at 360 pixels with the same font stack, leaving the placeholders visible. Use the filter to see these separately from gallery captures.

The harness records the namespace and variant through `Message::catalog_key` and obtains clipped text geometry from `Harness::message_inks`. It also reads `A11yNode::label_message` for control names. Equal translations keep distinct keys. The location files contain no formatted arguments. Treat the screenshots themselves as visible application data.

The [gallery catalogs](../../gallery/locales) have 2,337 messages in 40 families. Each section has a header such as `# catalog ShellMsg es version 1`. The main entry, a tooltip or an accessible description each get their own line. In embedded templates use `\n` for a newline, `\s` for a space and `\\` for a literal backslash. Escape literal braces by doubling them.

## Application API

```rust
let languages = Locales::<GalleryMessage>::new("en")
    .include("es", include_str!("../locales/es.txt"))
    .include("ar", include_str!("../locales/ar.txt"))
    .include("ja", include_str!("../locales/ja.txt"));

languages.provide(
    move |cx| cx[selected].clone(),
    move |cx| shell(cx),
)
```

The selector returns an `intl::Language`. It can read a cell, derive from user settings or follow `env::get(cx, env::Region)`. Use `.fallback_font("Arab", bytes)` for a custom OpenType fallback. The gallery already enables Inter and the Hebrew, Arabic and Japanese Noto fonts with Cargo features. The optional `font-japanese` feature bundles a subset of Noto Sans CJK JP Regular covering kana, Japanese punctuation, JIS X 0208 kanji and the gallery copy. It does not include every rare name or historical character. Fonts are available to the whole window for mixed-script text. The ICU data regeneration script takes the locale list from the directory and keeps the complete regional tables used by the gallery controls. It still needs the pinned data tools when regenerating the bundle.

[Locales](../../src/strings/locales.rs) indexes section boundaries when a file is registered. It builds and caches typed tables for requested fallback chains on first use. For example, a request for `es-MX` can use Mexican overrides, then shared Spanish copy, then source text. Formatting still sees `es-MX`. Inspect the order with `fallback_chain`. The framework supports partial overrides. The gallery's shipping check requires full translations.

The `message_root!` macro assembles the namespace registry from typed [message schemas](../../src/strings.rs). Code using the individual message types and code using the composed root share the same catalogs. Use `GalleryMessage::namespaces()` for extraction and `GalleryMessage::check_catalog(tag, source)` for strict checks, including duplicate and unknown sections, keys, message parts, field references and source stamps.

## Updates and state

The provider mounts children once. A message or formatting read in a rule subscribes that rule to the nearest locale scope. A language change updates regional preferences, catalog and layout direction, then publishes the new revision. Reusable text retains its typed message, allowing styled arguments, spans, tooltips and accessible names to update. Explicit layout overrides still apply inside the scope.

- Pass typed messages to components. Resolve a formatted string inside a reactive rule when an API requires a string.
- Use `Text::data` for filenames, server values and user input. A stored string has no message identity.
- Use `cx.translated_input(M::SaveChanges)` for an editable default. It follows the catalog until the first edit. The value stays user-owned even if it later matches the old translation again.
- Use `let (field, display) = cx.translated_draft(M::SaveChanges);` for editable copy also shown elsewhere. Pass `field` to the input and read `cx[display].clone()` in the preview. Its message identity disappears permanently on first edit.
- Use `Text::untranslated` for prototype copy that should appear in audits.

## Verification

From `ui/gallery` run the following commands.

```sh
cargo test --lib catalogs_cover_every_message
cargo test --no-default-features --features cli --bin craft
GALLERY_SCREENSHOTS=target/gallery-renders cargo test --test localized
cargo test --test identity --test stories --test pages --test component_tests
cargo check --target wasm32-unknown-unknown
```

From `ui` run `cargo test --test locales --test holes --test catalogs --test translations`.

The [render matrix](../../gallery/tests/localized.rs) checks 83 component stories, ten pages and five additional interaction states at 390 and 1280 pixels for each translation. The checks include text overlap, missing glyph IDs, the face and glyph sequence of a mixed Arabic canvas label, modal action bounds, validation and retry states. Separate switch tests cover focus, selection, IME composition, open dialogs, search and direction. [Framework tests](../../tests/locales.rs) cover registry validation, regional overrides, partial refinements, edited defaults, scroll and keyboard navigation.

SVGs show deterministic renderer output. They cannot certify a native input method, browser accessibility bridge, all possible clipping or translation quality. Live browser and native-speaker review remain useful. The Japanese composition test simulates preedit and commit through the web harness.
