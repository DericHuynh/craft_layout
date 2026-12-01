# Browser conformance

The conformance runner scores craft against the 6,604 browser-generated fixtures in Taffy's test suite. Each fixture describes a CSS tree and the rectangles Chrome computed for it. The runner translates each tree into craft parameters, solves it, and compares every node's parent-relative position and size with Taffy's 0.1 px tolerance. It reproduces Taffy's Ahem text measurer, where glyphs are 10 px squares and lines only break at zero-width spaces. [Runner](../../tests/conformance/main.rs) · [Translator](../../tests/conformance/translate.rs)

```sh
benchmarks/conformance/fetch.sh            # pinned Taffy revision into target/taffy-fixtures
cargo test --test conformance              # scoreboard and ratchet check
cargo test --test conformance -- --filter flex/ --verbose
cargo test --test conformance -- --update  # record the current passing set
```

A fixture is unsupported when it uses CSS that craft cannot express yet. The translator only maps properties whose craft counterpart has the same meaning. Fixtures listed in [`passing.txt`](../../tests/conformance/passing.txt) must keep passing, so a change that breaks one fails the run. The runner skips with a message when the fixtures are absent. Set `CRAFT_CONFORMANCE_DIR` to use another checkout.

| Category | Pass | Fail | Unsupported | Total |
| --- | ---: | ---: | ---: | ---: |
| block | 396 | 64 | 660 | 1,120 |
| blockflex | 24 | 16 | 12 | 52 |
| blockgrid | 12 | 44 | 0 | 56 |
| contain | 0 | 0 | 32 | 32 |
| flex | 744 | 316 | 1,680 | 2,740 |
| float | 0 | 0 | 160 | 160 |
| grid | 586 | 738 | 1,016 | 2,340 |
| gridflex | 0 | 16 | 28 | 44 |
| leaf | 20 | 8 | 32 | 60 |
| **All** | **1,782** | **1,202** | **3,620** | **6,604** |

Scored 2026-11-29 (phase H). Right-to-left fixtures translate to craft's mirrored frame (`children_origin_flipped.x`), with padding, margins and absolute insets kept physical as CSS keeps them; they pass at the left-to-right rate (593 and 567 of each half). Grids translate when craft can express them: column templates of px, `fr`, `minmax(px, fr)` and `repeat`, gaps, dense packing, explicit lines and spans, item alignment; the resolved column and row sizes Chrome reports are compared with `NodeView::grid_geometry`. Row templates translate too, from the same track vocabulary (`LayoutParams::grid_rows`, 2026-11-29: grid 38 → 254 passing). Block containers translate through `craft_css::BlockFlow`, which lowers them to columns with statically collapsed margins, shrink-to-fit widths and auto inline margins as alignment (2026-11-29: block 354 → 396 passing). Content-sized tracks translate too (`auto`, `min-content`, `max-content`, `fit-content(px)`, `minmax()` of those, and CSS's `fr` as `minmax(auto, fr)`), resolved by `grid_content` from each track's single-track items (2026-11-29: grid 254 → 586 passing). A grid item without a size counts its content toward its tracks while it stretches, and gets CSS's automatic minimum where its tracks read their items. Most failing grid fixtures now need implicit `auto` rows (craft's rows without a template are uniform), items spanning content tracks, or percentage and `auto-fill` tracks. Before phase H (the full solver, before 0.2): 545 pass, 191 fail, 5,868 unsupported. Most unsupported fixtures now use `auto` or content tracks, multi-line flex, flex-grow with a basis, overflow or floats.
