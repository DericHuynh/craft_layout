# Friction log

What got in the way while building apps on `craft_ui::rx`, written down as
it happened. Each entry: what happened, and what was done or what would
fix it. Newest app first.

## The examples (`examples/`, 2026-12-16)

Todo, form, data table and canvas editor, each under 100 lines, each
checking itself in `main` (run by `tests/examples.rs`).

### Fixed in the framework

1. **A control bound to a list row's item undid its own write.** The todo's
   checkbox binds `Binding::split(|cx| cx[item].done, |cx, v| edit the
   list)`. The binding checked whether the app refused the write by
   reading the getter right after `set`; the row's item follows the list
   a step later, so the getter still said the old value, the box was put
   back, and that wrote the old value. The count never moved. The check
   now runs once the write has settled (`rx::after_settle`, the queue
   `on_settled` uses). Test:
   `tests/kit.rs::a_rows_checkbox_bound_through_its_list_keeps_its_write`.

2. **A drag's release was also a click on what is under it.** The board's
   click deselects, so a dragged shape deselected itself. A press that
   moves past the drag slop (4 px) under `rx::Drag` now clicks nothing,
   as in browsers and native toolkits; one that barely moves still
   clicks. Tests: `tests/rx_components.rs::drag_then_click`.
3. **`Harness::text` of an empty field is its placeholder.** It reads what
   the field shows. `Harness::value` reads what it holds (`""` when
   empty), from the field's accessible value, which text fields now
   expose to screen readers as well. Test:
   `a_fields_value_is_what_it_holds_not_its_placeholder`.
4. **`Checkbox::label` took words, not a rule.** `label_with(|cx| ..)` on
   `Checkbox` and `Switch` follows cells, as `Button`'s does. Test:
   `a_label_with_a_rule_follows_its_cell`.
5. **Placing an element at coordinates** is `.place(At::overlay_with(..))`,
   not findable by its CSS name; `place` now carries the doc aliases
   `absolute`, `position` and `fixed`, with the coordinates form in its
   docs.

### Open

6. **A row's helpers cannot be named closures.** A closure taking the
   row (`|row: &mut Row<..>|`) does not satisfy `.row(..)`'s higher-ranked
   bound, and a closure over the page's cells that takes `&mut Ctx<'b>`
   cannot be called with a row's `Ctx<'c>`. The canvas editor inlines its
   row and writes its shape edit as a `fn` taking `Input<'c, _>`
   (`shapes.within()`). A `Row` alias with the bound spelled out, or
   helpers generic over the context, would read better.

### Worked well

- `cx.filter(store, ..)` under a `Table`: the search narrows the table
  and keeps its sort, with no code for either.
- `Field::error` with a rule: errors that show only after a try are one
  closure.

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
   `reactive/planes/tests/owner_delivery.rs::child_cleanup_never_delivers_to_a_parent_being_removed`.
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
   proportion to their bases. That needs a base offset in craft_flat's
   fill shares; it is not done.
8. **Writing an entry from outside its rows:** `Scratch::new().entry(keyed,
   key)` gives an entry's cells that borrow the scratch and are freed with
   it; the page's `set_children` writes a parent's `children` alone.
   Tests: `reactive/planes/tests/models.rs::effects_watch_a_field`,
   and the `Scratch` doctest.
9. **Number fields bind any number:** `NumberInput::new` takes a place of
   any `Numeric` (`f32`, `f64`, integers, and `Option` of each). The
   inspector binds `s.x` directly; the drafts and their effects are gone.
10. **Selection is O(1) per change:** `cx.selector(source)` and
    `selected.is(cx, &id)`. Test:
    `reactive/planes/tests/members.rs::members_agree_with_a_rule_per_row_and_run_only_changed_rows`.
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
