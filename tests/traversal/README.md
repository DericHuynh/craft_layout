# Traversal problems

Layouts where an engine built on tree passes (Blink's LayoutNG) and craft's dependency graph can disagree: a size that depends sideways or both ways through the tree (../../docs/history/FRAMEWORK.md §2.2's giraffe), which a pass settles by its order or a heuristic, and the graph settles by its edges. They complement the Taffy conformance fixtures (`tests/conformance`), which were not chosen for this.

- `fixtures/*.html`: the trees, in Taffy's fixture format (the `test_base_style.css` defaults: every `div` is a flex container, Ahem text with 10px glyphs). Each one's comment says which dependency it exercises.
- `generate.sh`: lays them out in Chromium, through Taffy's generator, into `xml/` (Chrome's rectangles). It needs the Taffy checkout from `benchmarks/conformance/fetch.sh`, `/usr/bin/chromium` and `/usr/bin/chromedriver`.
- `main.rs` (`cargo test --test traversal`): lays each fixture out with the conformance translator and checks craft's rectangles against `snapshots.txt`, which records them for every fixture, with Chrome's beside any that differs. A change to craft's answer on any of these fails the test until the snapshot is reviewed and rewritten (`-- --update`).

## The classes, and what Chromium 156 does

| Class | Fixtures | Chrome 156 | Craft |
| --- | --- | --- | --- |
| Giraffe, wrapping half: a stretched paragraph beside a label in a content-sized box | `giraffe_column_*`, `giraffe_block_paragraph`, `giraffe_grid_auto_track`, `giraffe_nested_columns`, `giraffe_paragraph_padding`, `giraffe_row_growing_text` | the CSS answer: the box is the paragraph's max-content | the same: the translator gives a stretched item a contribution and then the line's size |
| Giraffe, ratio half: a ratio box whose one axis is stretched | `giraffe_ratio_*`, `ratio_*`, `grid_ratio_second_column_pass` | in a row, the ratio box gets no width from its stretched height (the main axis is sized first); in a grid, the second column pass gives it one | the same in a row; nothing in a grid (0x0) |
| Cyclic percentages: a percentage of a content-sized box | `percent_*`, `block_percent_*`, `column_paragraph_height_from_stretch` | the CSS answer: the percentage counts as auto while the box is sized, then resolves against it (the child can overflow, or wrap narrower than its content) | the graph's answer where the content is wider than the siblings: the percentage of the size the siblings give |
| Definite after flexing or stretching (css-flexbox §9.8) | `percent_height_in_flexed_item`, `percent_height_in_stretched_item`, `percent_width_in_stretched_column_item` | resolves | the same |
| Intrinsic sizes of wrapping containers | `column_wrap_*`, `shrink_wrap_*`, `wrap_row_text_line_heights` | a column-wrap container counts all its columns; a capped shrink-to-fit box keeps the cap, not its widest line | the same, except text items in a column wrap |
| min-content | `giraffe_column_min_content`, `flex_*_min_content` | per CSS | the same for a row; a `min-content` column with a paragraph takes the paragraph's max-content (`flex_column_min_content` cannot tell the two apart: add a fixture that can) |
| Grid passes | `grid_*` | per CSS, with the second column pass | the same, except the ratio box above |

## Found differences (2026-12-05)

Recorded in `snapshots.txt`; none is fixed or listed as a divergence yet.

- **Cyclic percentages** (`percent_width_content_wider`, `percent_width_full_content_wider`, `block_percent_width_content_wider`, `column_paragraph_height_from_stretch`): craft keeps the graph's answer. CSS asks for Chrome's, so by PARITY.md's rule this is to match, not to strip, unless the policy says otherwise.
- **A ratio box beside stretched items** (`giraffe_full`, `giraffe_ratio_height_from_label`), fixed 2026-12-05: the ratio box's width read its flexed height, closing a cycle through the content-sized column (its width reads the box's, which reads the line, which reads the column), so the stretched siblings got width 0. Now a ratio across a flex line transfers the item's basis for its contribution (`sizing_requests::ratio_source`) and the flexed size for its Final (`sizing_finish::final_base`), as css-flexbox §9.9.2 and css-sizing-4 §5.1 ask.
- **Text items in a column wrap** (`column_wrap_text_items`): width 0 where Chrome gives their text width. Likely a defect.
- **`width: min-content` column** (`giraffe_column_min_content`): craft sizes it to the max-content (120) where Chrome uses the largest min-content (80). Likely a defect.
- **A ratio box in a grid row** (`grid_ratio_second_column_pass`): 0x0 where Chrome's second column pass gives 40x40.
- **Unsupported by the translator**: percentage padding and margins inside a content-sized box (`percent_padding_in_fit_content`, `percent_margin_in_fit_content`).

The ratio half's row case (`giraffe_ratio_stretched_in_row`) is where Chrome keeps a traversal artifact (the stretched height does not size the ratio box's width, which the graph could follow), and craft reproduces it, as PARITY.md's first step asks; it is the candidate to strip back.
