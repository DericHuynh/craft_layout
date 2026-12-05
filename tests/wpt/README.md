# web-platform-tests

Craft scored against the layout tests of [web-platform-tests](https://github.com/web-platform-tests/wpt) that check boxes with `check-layout-th.js`: elements carry `data-expected-width`, `data-expected-height`, `data-offset-x`, `data-offset-y`, `data-expected-client-width` and the like, and `checkLayout(selector)` compares them. Their expected values are the test authors' reading of the specifications, not a browser's. That is what the Taffy fixtures (`tests/conformance`, Chrome's rectangles) and `tests/traversal` (snapshots beside Chrome) do not give.

## Running

```sh
tests/wpt/fetch.sh                 # sparse checkout at a pinned revision into target/wpt
node tests/wpt/extract.mjs         # Chromium: tests -> target/wpt-cases (about 10 minutes)
cargo test --test wpt              # scoreboard + ratchet (tests/wpt/passing.txt)
cargo test --test wpt -- --verbose | --unsupported | --filter css-grid | --update
```

Without `target/wpt-cases` the test prints a note and passes, so a checkout without the browser still runs `cargo test`.

## How a test becomes cases

`extract.mjs` serves `target/wpt` over HTTP, with `recorder.js` in place of `/resources/check-layout-th.js` and empty stubs for `testharness.js`. It then loads every test that uses check-layout in headless Chromium (over the DevTools protocol, Node's built-in WebSocket, no packages). `recorder.js` defines `checkLayout`: each element the selector matches is one subtest, as in check-layout-th.js, and becomes one case:

- **Input.** The case starts at the checked element, or at its parent when the parent carries expectations. If that box's parent does not lay it out in block flow (a flex or grid item), the case climbs to the nearest ancestor that is in block flow. That ancestor sits in a block of its containing block's width, as in the page. Each element becomes the translator's XML (Taffy's attribute vocabulary, `tests/conformance/translate.rs`), with the computed values from Typed OM (`computedStyleMap`), which keeps percentages and `auto`. Grid templates are read as declared. A floated case root is shrink-to-fit, as an absolute box is: its float only places it among the test's other containers.
- **Text** is supported in Ahem only. It is measured at the element's font size and line height, white space collapsed, breaking at spaces (`AhemText::styled`).
- **Checks.** Each `data-*` expectation is kept with Chrome's value beside it. An offset whose `offsetParent` is in the case is measured in craft; for one outside it, Chrome gives the anchor from the case root's border box. Craft therefore never needs to know where the root sits in the page.
- **Unsupported** content is recorded with the reason instead of translated: inline layout (text beside elements, `<br>`, `display: inline*`), vertical writing modes, generated content, other fonts, replaced elements, transforms. Properties the translator has no rule for are reported by it.

The runner passes a case when every check craft compares is within a pixel (check-layout-th.js's tolerance). It does not compare scroll sizes, `data-total-*` or computed-value checks.

## Scoreboard (2026-12-05, WPT 47fcb9dc, Chromium 156)

| | pass | fail | unsupported | Chrome misses |
| --- | ---: | ---: | ---: | ---: |
| css/CSS2 (normal-flow) | 10 | 0 | 12 | 0 |
| css/css-align | 4 | 0 | 1,698 | 86 |
| css/css-flexbox | 1,258 | 57 | 2,220 | 23 |
| css/css-grid | 838 | 358 | 7,202 | 493 |
| css/css-position | 0 | 0 | 90 | 0 |
| css/css-sizing | 86 | 77 | 1,888 | 1 |
| all (1,033 tests, 15,798 cases) | 2,196 | 492 | 13,110 | 603 |

"Chrome misses" counts cases where Chrome's own value is off by a pixel or more: mostly grid-lanes (masonry), which Chrome has not fully shipped.

Failures by area: grid layout algorithm (186), grid definition (57), grid-lanes (53), `stretch` sizes (39), grid items (22), flexbox abspos (22), grid model (17), flex intrinsic sizes (16).

Unsupported, by reason (a case can have several):

- inline layout: `<br>` (4,479), text beside elements (3,383), and `display: inline-block`, `inline-grid` and `inline` (about 1,700);
- vertical writing modes (2,518);
- `::before` content (1,296);
- text in other fonts (about 1,100);
- `<canvas>` and `<img>` (847);
- baseline alignment (198);
- `aspect-ratio: auto w / h` (208);
- `repeat(auto-fill | auto-fit)` (215);
- `grid-auto-flow: column` (125).
