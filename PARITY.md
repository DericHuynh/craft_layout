# Chromium parity

craft is scored against Chrome's own rectangles: the 6,604 browser-generated fixtures of Taffy's suite (`benchmarks/conformance/README.md`, `cargo test --release --test conformance`). This document is the plan for closing the gap and its running record.

## Process

1. **Match one to one.** For each missing feature, reproduce Chrome exactly: the CSS algorithm as Chrome runs it, in craft_layout (with its proofs) where it is layout, in the translator (`tests/conformance/translate.rs`, later `craft_css`) where it is only a mapping. A fixture that fails is a bug in craft until shown otherwise.
2. **Strip back.** Where Chrome's result exists only because of how a browser computes layout, not because CSS asks for it, craft keeps the better answer. The class is FRAMEWORK.md §2.2's giraffe: a dependency that runs sideways or both ways (a wrapping paragraph sized by a sibling label, an image's width from its height), which a tree-pass engine settles by a heuristic. Such a behavior is first reproduced (so it is understood, not guessed at), then removed, and every fixture it decides goes in `tests/conformance/diverges.txt` with the reason. The runner scores those `diverges`, and fails if one passes again.
3. **Keep it.** `tests/conformance/passing.txt` ratchets what passes.

## Where it stands

2026-12-04 (start): **2,951 pass, 593 fail, 0 diverge, 3,060 unsupported**; now **3,827 pass, 489 fail, 2,288 unsupported** (fixtures come in fours: border-box and content-box, left-to-right and right-to-left).

| Category | Pass | Fail | Diverges | Unsupported | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| block | 573 | 123 | 0 | 424 | 1,120 |
| blockflex | 40 | 8 | 0 | 4 | 52 |
| blockgrid | 56 | 0 | 0 | 0 | 56 |
| contain | 0 | 0 | 0 | 32 | 32 |
| flex | 1,449 | 175 | 0 | 1,116 | 2,740 |
| float | 0 | 0 | 0 | 160 | 160 |
| grid | 1,637 | 167 | 0 | 536 | 2,340 |
| gridflex | 28 | 0 | 0 | 16 | 44 |
| leaf | 44 | 16 | 0 | 0 | 60 |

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

## Phase 1 design: flexible lengths from a basis

- **Declaration.** `SizeBase::Flex { shrink, sized }` on the item's main axis: its Regular size is the flex basis (`Pixels`, `FitContent`, `Frac`), `fill_weight` is `flex-grow`, `shrink` is `flex-shrink`; its `min_size`/`max_size` are CSS's (`Automatic` for `min-width: auto`).
- **Reads.** The stack parent's `EvenShare` reads a Flex child as it reads a child with a `Fill` declaration: its Regular, Min and Max words (`wrap_has_fill` counts it), never its Final. The child's Final reads its own declarations and, new, its stack parent's `EvenShare` (`inputs(Final)`).
- **The line (css-flexbox §9.7).** The producer sums the line's outer hypothetical sizes (fixed children's Finals, `Fill` children's floors, Flex children's `clamp(basis, min, max)`) and grows when they are less than the inner size, else shrinks. Flex children that cannot flex (factor zero; growing with a basis above their hypothetical size, shrinking with one below) are fixed at their hypothetical size; the rest enter the verified freeze loop in excess-over-basis coordinates: the budget less their bases, bounds `min − basis` and `max − basis`, weight `flex-grow` or `flex-shrink × basis`. The share it publishes is signed (negative when shrinking); a line with no Flex child keeps today's floor at zero. When the unfrozen factors sum below one, the free space is scaled by that sum.
- **The item.** `Final = clamp(basis + w·s, min, max)`, with `w` the grow factor when `s ≥ 0`, else `flex-shrink × basis`. This is the freeze loop's own result: a child frozen at a bound stays past it as the share moves the other way.
- **Automatic minimum.** CSS's content-based minimum is capped by the specified size suggestion: a definite declared size caps it, and a flex item's basis only when that basis is its declared size (`sized`, `SizeBase::caps_minimum`; `flex-basis: 0` does not cap it). The cap applies in the Final, the share terms and intrinsic rows.
- **Wraps.** A flex item in a wrap reads its own line's share from the line words.
- **Fast paths** reject the rule (`custom_size_rule`), so only the verified general path runs it.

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
- 2026-12-04, 3,439 → 3,827: phase 1, flexible lengths (design above). Every flex item is a `SizeBase::Flex` item now (the translator's zero-basis `Fill` and shrink emulation are gone); a `stretch` basis stays a `Fill`; a percentage basis of an indefinite container is `content`. Engine: `fill_compaction::flex_share` (verified against `flex_line_share`), the Final's new share input through the topology's `flex_parent`, the capped automatic minimum; ordered frames decline flex nodes. `proofs/view.rs` 2,363 verified, 0 errors, both configurations. The runner no longer fails on two hints whose outcome is CSS's own: `FitContentCollapsed` (an empty item from a zero basis) and `ImpossibleFracChildren` (percentages of a content-sized box, which CSS sizes as `auto`); rectangles are still compared.
- 2026-12-04, 3,827 → 3,946: a scrollbar gutter comes out of the content box under either `box-sizing` and sits at the inline end (the left, right to left); a box is never smaller than its padding and borders (size, maximum and minimum floored), while a gutter gives way to the size. A block box's stretched width is not floored by its gutter (`block_overflow_scrollbars_overridden_by_available_space`, open).
- 2026-12-04, 3,946 → 4,006: `aspect-ratio` bounds transfer through the ratio to an axis the author left `auto` (css-sizing-4 §5.2); the ratio-derived axis of an in-flow block or grid box has its min-content as automatic minimum (not a flex item's, not an absolute box's, as Chrome); a stretched flex item stretches even with a ratio, which then derives its main size. Eight fixtures moved from failing to unsupported (`aspect-ratio without a definite axis` after stretching).
- 2026-12-04, 4,006 → 4,054: a wrap whose cross size comes from its lines (an `auto` cross size without bounds, in a box sized to content) has no free cross space, where every `align-content` value packs lines at the start: the translator accepts those. A definite cross size still needs `align-content` in the engine (phase 4); `normal`/`stretch` is most of it. Absolute shrink-to-fit (the available width less margins and insets caps the max-content) is an open gap.
- 2026-12-04, 4,054 → 4,080: an absolute box's `auto` width shrinks to fit (CSS 2 §10.3.7): `FitContent` between a `MinContent` minimum and a `Fill` maximum, a single inset folded into the margin on its side so the maximum leaves it out; the root is placed freely with its margins, and an absolute root shrinks to fit the viewport with a content height. Engine gap found: `MinContent` of a block container whose child is a `Fill` box comes out at max-content (`block_absolute_shrink_to_fit_excludes_margin`, its block case).
- 2026-12-04, 4,080 → 4,122: relative offsets, in the engine: `LayoutParams::offset` moves a placed box and its descendants and nothing reads it (placement-only edits). Verified at the one publication point (`placement_node::publish`/`write_snapped`, `emit`); the leaf shortcuts take only unmoved leaves; the batch fast paths decline offsets. Pixel offsets only; percentage offsets stay unsupported. `proofs/view.rs` 2,364 verified, 0 errors, both configurations.
- 2026-12-04, 4,122 → 4,150: a flex item's `auto` margins across its line align it there and keep it from stretching (css-flexbox §8.1). The case where an item overflows its line (CSS then treats the margins as zero, a start alignment) is not reproduced; no fixture reaches it. Main-axis auto margins need the engine (the leftover space after flexing, split among them before `justify-content`).
- 2026-12-04, 4,150 → 4,242: automatic margins along a line, in the engine: `LayoutParams::auto_margins` (placement only, sizing reads them as zero). A stack shares the space its in-flow children leave among their automatic margins on its axis before arranging (`stack_start`, or lazily from the first such child, `auto_space`, since the cursor already holds the children before it); `zero_margins` counts them, so every leaf shortcut and batch fast path declines such children. Wraps (per-line shares) and absolute boxes' auto margins are still unsupported. `proofs/view.rs` 2,366 verified, 0 errors, both configurations.
- 2026-12-04, 4,242 → 4,436: multi-line `align-content`, in the engine: `Lines::align` arranges a wrap's lines across it and `Lines::stretch` grows each by an equal part of the room they leave (placement only; `wrap_lines_start` measures the lines with the verified `scan_placed_line`). The packed-leaf and roster shortcuts take only packed lines (`greedy`). A wrap whose stretched lines would resize the items stretched across them stays unsupported (that needs the container's Final as an input of those items' sizes). Found and fixed: `ChildrenLayout::same_input` ignored `Lines` fields beyond the gap (interning merged two different wraps); it now destructures exhaustively. Translator: an unstretched flex item's width fits its content to a single line (`Fill` maximum, `MinContent` minimum); an in-flow right-to-left root starts at the right of a viewport with a width. `proofs/view.rs` 2,368 verified, 0 errors, both configurations.
- 2026-12-04, 4,436 → 4,500: `flex-wrap: wrap-reverse` is a flipped cross axis (`children_origin_flipped`): lines stack, and `flex-start`/`flex-end` align, from the cross end, while `start`/`end` (`align-items`, `align-self`, `align-content`, and `self-start`/`self-end`) keep the container's sides.
- 2026-12-04, 4,500 → 4,640: an absolute box's `auto` margins (CSS 2 §10.3.7, §10.6.4): with both insets and a size they take the space left, both centring the box (unless it overflows the containing block, where the start margin is zero: decided where the containing block's size is in pixels, else unsupported), one pushing it to the other side; otherwise they are zero. An in-flow block box's vertical `auto` margins are zero.
- 2026-12-04, 4,640 → 4,700: an absolute box's percentage insets and sizes are of its containing block's padding box (less a scrollbar gutter): resolved in pixels where that box's size is. Open: percentages of a containing block sized by content, and an absolute box's static position in block flow after in-flow siblings (`*_absolute_resolved_insets`, its third container), which needs the engine.
- 2026-12-04, 4,700 → 4,770: percentage paddings and margins, on every side, are of the containing block's width (CSS 2 §8.3–8.4): resolved exactly (`Style::percent_of`, the percent as a length; `Value::Percent`'s 1/65536 fraction loses the last digits of `1%`, which pixel snapping then shows) where that width is in pixels. A grid item's containing block is its grid area: its percentages stay unsupported (the cyclic-percentage case, to reproduce before deciding whether it diverges).
- 2026-12-04, 4,770 → 4,900: a single-line flex container ignores `align-content` (css-flexbox §8.4). Engine: an automatic minimum is capped by a definite maximum (css-flexbox §4.5) in the Final, share terms and intrinsic rows alike, so a content-based minimum no longer exceeds `max-height`; `row_input`'s spec now reads the bounded minimum, as the code does. `proofs/view.rs` 2,370 verified, 0 errors, both configurations.
- 2026-12-04, 4,900 → 4,908: `display: flow-root`, a block container that starts a formatting context of its own (`craft_css::BlockFlow::own_context`).
- 2026-12-04, 4,908 → 4,960: `safe` alignment, in the engine (placement only): `LayoutParams::safe` places an item larger than its space (a stack's or line's cross extent, a grid area) at the start (`aligned_axis`), and `LayoutParams::safe_arrange` starts a stack's or line's children where they overflow (`safe_line_start`); the batch fast paths decline both. Translator: `safe`/`unsafe` on `justify-content`, `align-items`, `align-self`, `justify-self` and a block's `align-content`; an absolute box's safe static position stays unsupported. `proofs/view.rs` 2,371 verified, 0 errors, both configurations. Open: a `flow-root` child with `height: stretch` whose top margin collapses through its parent (Chrome stretches it to the parent's full height).
- 2026-12-04, 4,960 → 5,040: the runner accepts craft's `MinAboveMax` hint (the minimum wins, as in CSS; rectangles still compared). An absolute child of a grid without insets sits in the grid's padding box, aligned there by its `justify-self`/`align-self` (css-grid §10.1); centring in uneven padding and `self-start`/`self-end` stay unsupported.
- 2026-12-04, 5,040 → 5,052: `justify-content: start`/`end` keep the container's sides in a reversed direction; `self-start`/`self-end` follow the item's own direction on a horizontal cross axis.
- 2026-12-04, 5,052 → 5,060: an absolute box's static position in block flow, in the engine: `LayoutParams::static_position` places a free child of a stack from where the stack's cursor stands at its turn (placement only; verified in `stack`).
