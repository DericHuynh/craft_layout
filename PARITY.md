# Chromium parity

craft is scored against Chrome's own rectangles: the 6,604 browser-generated fixtures of Taffy's suite (`benchmarks/conformance/README.md`, `cargo test --release --test conformance`). This document is the plan for closing the gap and its running record.

## Process

1. **Match one to one.** For each missing feature, reproduce Chrome exactly: the CSS algorithm as Chrome runs it, in craft_layout (with its proofs) where it is layout, in the translator (`tests/conformance/translate.rs`, later `craft_css`) where it is only a mapping. A fixture that fails is a bug in craft until shown otherwise.
2. **Strip back.** Where Chrome's result exists only because of how a browser computes layout, not because CSS asks for it, craft keeps the better answer. The class is FRAMEWORK.md §2.2's giraffe: a dependency that runs sideways or both ways (a wrapping paragraph sized by a sibling label, an image's width from its height), which a tree-pass engine settles by a heuristic. Such a behavior is first reproduced (so it is understood, not guessed at), then removed, and every fixture it decides goes in `tests/conformance/diverges.txt` with the reason. The runner scores those `diverges`, and fails if one passes again.
3. **Keep it.** `tests/conformance/passing.txt` ratchets what passes.

## Where it stands

2026-12-04 (start): **2,951 pass, 593 fail, 0 diverge, 3,060 unsupported**; now **3,439 pass, 505 fail, 2,660 unsupported** (fixtures come in fours: border-box and content-box, left-to-right and right-to-left).

| Category | Pass | Fail | Diverges | Unsupported | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| block | 409 | 115 | 0 | 596 | 1,120 |
| blockflex | 24 | 16 | 0 | 12 | 52 |
| blockgrid | 52 | 4 | 0 | 0 | 56 |
| contain | 0 | 0 | 0 | 32 | 32 |
| flex | 841 | 271 | 0 | 1,628 | 2,740 |
| float | 0 | 0 | 0 | 160 | 160 |
| grid | 1,581 | 151 | 0 | 608 | 2,340 |
| gridflex | 4 | 20 | 0 | 20 | 44 |
| leaf | 40 | 16 | 0 | 4 | 60 |

## Phases, by fixtures unlocked

| # | Gap | Fixtures | Work |
| --- | --- | ---: | --- |
| 1 | Flexible lengths from a basis: `flex-grow` and `flex-shrink` over `flex-basis` (css-flexbox §9.7), the basis failures | 382 + ~70 failing | engine: a Fill item's base. In excess-over-base coordinates §9.7 is craft's verified freeze loop unchanged (budget less Σbase, bounds less base); grow weights the share by `flex-grow`, shrink by `flex-shrink × base`. |
| 2 | Auto margins (in flow and out of flow) | 176 + 48 | engine: free space to auto margins before `justify-content` |
| 3 | Baseline alignment (`align-items/self: baseline`) | 252 | engine: first-baseline export from text and boxes |
| 4 | Multi-line flex: `align-content` values, `wrap-reverse` | 352 + 188 + 68 | engine: line packing and stretching |
| 5 | Absolute positioning: both insets, percentages, auto margins, the static position | 292 + ~40 failing | engine (free placement) |
| 6 | Percentage margins and padding (of the containing block's width) | ~150 | engine: margins and padding as lengths that resolve late |
| 7 | `aspect-ratio` without a definite axis, with min/max transfer | 120 + ~20 failing | engine; a likely source of stripped fixtures |
| 8 | Block flow: vertical margins (collapsing through, with auto heights), `flow-root` | ~70 failing + 12 | craft_css |
| 9 | Grid: `auto-fill`/`auto-fit`, more than 8 tracks, intrinsic tracks, `grid-auto-flow: column` | 38 + 28 + 40 failing + 20 | engine |
| 10 | Relative offsets | 60 | engine (small: an offset after layout) |
| 11 | `safe` alignment, `stretch` sizes, `min-content` widths, `writing-mode` | ~150 | mixed |
| 12 | Floats | 172 | new: block flow with exclusions |

Out of scope unless asked: `flex-wrap: balance` (116, a Chrome experiment, not in a CSS specification) and `contain` (32).

## Expected divergences (to confirm by reproducing first)

- **The giraffe, wrapping half.** A content-sized box whose `Fill` child wraps: craft gives the child the width its siblings give the box, and wraps it there. CSS (and Chrome) size the box to the paragraph's unwrapped max-content. Craft's answer is the one the dependency graph has.
- **The giraffe, ratio half.** An `aspect-ratio` item sized from its other axis inside a content-sized parent: Chrome transfers through intrinsic contributions in one pass.
- **Cyclic percentages.** A percentage of a content-sized parent: CSS treats it as `auto` while sizing the parent, then resolves it against the result, so the child can overflow the box it was a percentage of.

Each is a hypothesis until phase work reproduces Chrome's number exactly; only then is it stripped and listed.

## Record

- 2026-12-04: plan, inventory, `diverges.txt` and the runner's `diverges` column.
- 2026-12-04, 2,951 → 3,113: a scroll container is a block formatting context of its own (its children's margins stay in, it never collapses through), and so is any box that is not a block container (an empty flex or grid container), in `craft_css`; a stretched flex item counts its content and margins toward its line's cross size, then fills the line less its margins (css-flexbox §9.4), unless the line is a definite single line (§9.8), where it stays a definite `Fill` that its percentages read. blockgrid complete (56/56).
- 2026-12-04, 3,113 → 3,399: an absolute child of a flex container without insets sits at its static position (css-flexbox §4.1: `justify-content` and its alignment as the only item); insets count from the padding box, end insets and both insets with an `auto` size translate, and an absolute box's margins apply (`free_margins`). Engine: a free node's margins are physical on a flipped axis too (its start margin is `margin[1]` there), as `LayoutParams::margin` says; spec and code changed together, `proofs/view.rs` 2,343 verified, 0 errors, both configurations. A percentage of an indefinite viewport axis is `auto` (this passes `chrome_issue_325928327`, the giraffe's ratio half, which Chrome now gets right too). `aspect-ratio` with neither axis given takes its height from its content width; `stretch` sizes are `Fill`, `min-content` is `MinContent`.
- Engine gap found: a grid item's min-content contribution is read from its `Min` slot only when its minimum is `Automatic`; with a declared `min-width` it falls back to its max-content (the 40 `grid_intrinsic_track_sizes_001_*` failures). Needs the item's min-content measured apart from its minimum.
- 2026-12-04, 3,399 → 3,439: a block container's `align-content` aligns its content as one subject (css-align-3 §5.4), distribution falling back as for one subject; `align-items` does not apply to it.
