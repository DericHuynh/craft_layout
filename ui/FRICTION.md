# Friction log

What got in the way while building apps on `craft_ui::rx`, written down as
it happened. Each entry: what happened, and what was done or what would
fix it. Newest app first.

## Design page (`gallery/src/pages/design.rs`, 2026-12-03)

A canvas editor after Figma: shapes as entries of one keyed collection,
frames that hold shapes, a layers tree, an inspector, drag to move and
resize, undo. About 620 lines.

### Fixed in the framework

1. **An owner's effect could run after the scopes it disposes.** A flush
   delivered pending effects by slot index, and slots are reused, so an
   effect in a row's scope could sit in an older slot than the region
   that owns the row. Deleting a shape removed its entry; the inspector's
   effect read the gone entry before the inspector region disposed it, and
   panicked (`an entry's key is in its collection`). Effects now carry
   their creation number and a round delivers in that order: an owner is
   always made before what it makes. Test:
   `reactive/tests/scopes.rs::an_owner_runs_before_the_scopes_it_may_dispose`.
2. **A keyed region mounted new rows before disposing gone ones.** Moving
   the selection made the new inspector while the old one still stood:
   duplicate ids, and the old row's rules could run once more. Gone rows
   are now disposed first.
3. **No public way to place an element out of flow at insets that
   follow cells.** `.overlay(child, |at| ...)` places a child statically;
   the virtual list and the slider reached into crate-private
   `OverlayItem::out_of_flow()` and `ItemSpec::base`. Added
   `Element::placed_with(|cx, at| at.left(..).top(..))`; the slider uses it.
4. **A scroll container in a row was floored at its content.** The
   keep-content rule gave it `min-width: min-content`; CSS gives a scroll
   container an automatic minimum of 0 (css-flexbox §4.5). It is exempt
   now.
5. **In a wrapping row, an item wider than the row never shrank.** CSS
   shrinks an item alone on a line to the line. A non-growing item is now
   capped at the line. Test: `tests/flex.rs::an_item_wider_than_its_line_shrinks_to_it`.
6. **`Harness::drag(from, to)` scrolls `from` into view, but takes `to` in
   window coordinates**, so a drag computed from earlier bounds lands
   wrong after the scroll. Added `Harness::drag_by(from, (dx, dy))`.

### Fixed after the first pass

7. **A growing item with a basis never shrank below its basis.** It
   lowered to size = basis, minimum = its share; with a minimum of its own,
   to a floor of `max(basis, minimum)`. Now it is never wider than its
   line (`max = 100%`), and an own pixel minimum no larger than the basis
   is no floor while the basis holds, so the phone's canvas fits its card.
   Still not CSS: several growing items whose bases overflow a line that
   does not wrap each stop at the line instead of sharing the shrink in
   proportion to their bases. That needs a base offset in the fill
   solver's children (`FillChild`, `craft_layout/src/fill_compaction.rs`),
   which is verified; it is not done.
8. **Writing an entry from outside its rows:** `Scratch::new().entry(keyed,
   key)` gives an entry's cells that borrow the scratch and are freed with
   it; the page's `set_children` writes a parent's `children` alone.
   Tests: `reactive/tests/aspects.rs::an_entry_from_scratch_writes_its_field_alone`,
   and the `Scratch` doctest.
9. **Number fields bind any number:** `NumberInput::new` takes a place of
   any `Numeric` (`f32`, `f64`, integers, and `Option` of each). The
   inspector binds `s.x` directly; the drafts and their effects are gone.
10. **Selection is O(1) per change:** `cx.selector(source)` and
    `selected.is(cx, &id)`. Test:
    `reactive/tests/scopes.rs::a_selector_runs_the_old_and_the_new_row_alone`.
11. **One rule per `style_with`:** an element's reactive styles are rules
    of their own, overlaid in order. A shape's place, size, paint, ring and
    visibility run apart: a drag runs the place rule alone.
12. **Recursive views need two lifetimes:** documented in
    `../docs/history/REACTIVE.md` ("Building apps").
13. **Fields that never change:** not friction after all; a row reads one
    at build (`cx[s.kind]`), outside any rule, and nothing tracks it.
14. **Dragging:** `Element::on_drag` with `DragPhase::{Start, Move, End}`
    and the delta since the press; it keeps the press from starting a drag
    on the elements around.
15. **Icon buttons:** `Button::icon_only(icon, message)`.
16. **Messages passed on twice:** `#[derive(Copy)]` on a `#[messages]` enum
    whose arguments are `Copy` (documented on the macro).
17. **A page is one line:** the gallery's `pages!` list in `app.rs` makes
    the `Page` enum, its titles (`PageTitle`), icons and views, and the
    message root. The identity test walks `Page::ALL`, which now includes
    Reactivity (its starter names went through messages).
18. **Size:** there is no wasm size budget any more (decided 2026-12-03);
    the budget test is gone.

### Worked well

- Entry fields as handles: a drag of one shape ran its own canvas rule
  and the inspector's X and Y, and nothing in the layers tree
  (`the_design_editor_drags_selects_deletes_and_undoes_in_scopes` prints
  the counts: canvas 4, layers 0, inspector 4 for a four-step drag).
- Scopes as ownership: deleting a frame dropped its children's canvas,
  layer and inspector scopes with no bookkeeping; undo brought them back
  by reinserting entries.
- The identity and contrast tests caught real problems on the first run
  (a starter headline at 3.6:1).
