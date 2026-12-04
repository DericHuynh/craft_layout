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

### Open

7. **A growing item with a basis never shrinks below its basis.** It
   lowers to size = basis, minimum = its share of the line, so on a phone
   the canvas (`grow 4, basis 440`) stays 440 wide in a 316 px card, and
   `max_w(relative(1.0))` loses to the minimum. CSS ignores grow on an
   overflowing line and shrinks from the basis. This needs the engine's
   flex model (craft_layout and its proofs), not the lowering. The flex
   test notes the gap.
8. **Writing an entry from outside its rows.** A handler that edits a
   parent's `children` has no handle to the parent's cells: `cx.entry`
   allocates cells in the calling scope on every call (a leak until that
   scope ends), so the page writes the whole entry (`insert`), and every
   rule on the parent runs. Wanted: a write to one field of an entry by
   key that allocates nothing, e.g. `cx.update_field(shapes, id,
   Shape::children, |c| c.push(new))`.
9. **Number fields only bind `Option<f64>`.** Shape geometry is `f32`, and
   `lens` maps by reference, so it cannot convert. Each X/Y/W/H field
   keeps a draft cell and two effects syncing it with the shape (they
   don't echo, since effects skip equal values; still four cells and eight
   effects for four numbers). Wanted: `NumberInput` generic over its
   number type, or a by-value `Bind` adapter (`map(place, get, set)`).
10. **Selection is O(n) per change.** Each shape and each layer row
    derives `selected == id`; a selection change recomputes all of them
    (cheap, and only two restyle). Solid's `createSelector` makes this
    O(1): a `cx.selector(source)` whose `is(key)` wakes only the old and
    the new key.
11. **One rule per element.** Every `style_with` (and `placed_with`) on an
    element folds into one rule, so a shape's position, size, paint and
    selection ring run together. Fine-grained by element, not by
    property.
12. **Recursive views need two lifetimes.** `View` is invariant, so a
    function a row calls, `fn shape_view(cx: &mut Ui<'c>, env: &'c Env<'c>)`,
    fails with "returning this value requires that `'1` must outlive `'c`";
    the fix is `fn shape_view<'c, 'b: 'c>(cx: &mut Ui<'c>, env: &'b Env<'b>)`.
    Worth a line in REACTIVE.md, or a type that hides the second lifetime.
13. **Fields that never change.** A shape's `kind` is fixed, but there is
    no way to say so: the row reads it untracked at build
    (`cx.ctx().get(shapes, &id)`) to choose its children. A `#[constant]`
    field, or entries that hand back their value at row build, would say
    what is meant.
14. **Dragging is all by hand.** Pointer capture to the pressed path
    works well, but a drag is a `Drag` state cell, `stop_propagation` on
    press so frames around do not start one too, a check of the id in
    every ancestor's move handler, snapping, and an undo step on the first
    move: about 40 lines. An `on_drag(start, moved(dx, dy), end)` helper
    would hold most of it.
15. **Icon-only buttons** are `Button::new("").icon(..).tooltip(..)`; an
    `IconButton::new(icon, message)` would name it once.
16. **`messages!` enums are not `Copy`** when a variant holds another
    message enum (`Named(DesignShape, u32)`), so using one twice needs a
    `.clone()`.
17. **A page is eight edits in five files**: the page module, `pages/mod.rs`,
    `ShellMsg`, `message_root!`, `Page` and `Page::ALL`, its title, icon
    and view in `app.rs`, `lib.rs`'s re-export of its ids, and the
    identity test's page list. A registry (one `pages!` list) would make
    it one.
18. **Size.** The page costs about 134 KB of wasm, spread thin: each
    closure instantiates the generic wrappers around it again
    (`with_contexts`, `Ui::effect`, `handler`, `on_click`, and message
    formatting). The gallery is 4,182,830 bytes of its 4,194,304-byte
    budget, so the next page does not fit. Erasing those wrappers into
    `dyn` (as `region_erased` did) is the lever; `with_contexts` grew when
    erased last time, so it needs measuring per wrapper.

### Worked well

- Entry fields as handles: a drag of one shape ran its own canvas rule
  and the inspector's X and Y, and nothing in the layers tree
  (`the_design_editor_drags_selects_deletes_and_undoes_in_scopes` prints
  the counts: canvas 4, layers 0, inspector 7 for a four-step drag).
- Scopes as ownership: deleting a frame dropped its children's canvas,
  layer and inspector scopes with no bookkeeping; undo brought them back
  by reinserting entries.
- The identity and contrast tests caught real problems on the first run
  (a starter headline at 3.6:1).
