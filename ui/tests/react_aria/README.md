# React Aria accessibility ledger

The bar for craft_ui's accessibility is React Aria's. Every test case in
react-spectrum (commit 1f14b1a, see `INVENTORY.md`) has a line in one of the
`*.ledger` files here, tab-separated:

    <package/file>::<describe path> > <test name>	ported	<tests file>::<test fn>
    <package/file>::<describe path> > <test name>	n/a	<why it does not apply here>
    <package/file>::<describe path> > <test name>	gap	<the behavior craft_ui lacks>
    <package/file>::<describe path> > <test name>	todo

`<package/file>` is the file under `packages/react-aria/test/` (`focus/FocusScope.test.js`),
`rac/<file>` under `packages/react-aria-components/test/`, or
`stately/<package>/<file>` under `packages/react-stately/test/`. The describe
path is joined with ` > `; a name that repeats in one file gets ` (#2)`.
`it.each` tables are one line, their name keeping its `%s`.

What counts as accessibility parity: what assistive technology is told
(roles, names, descriptions, states and properties, relations, set
positions), keyboard interaction (arrows, Home/End, Page keys, typeahead,
RTL), focus management (scopes, containment, restore, auto focus,
focus-visible, roving and virtual focus), press/hover/long-press semantics
including keyboard and screen-reader (virtual) clicks, live announcements,
landmarks, overlays (hiding outside a modal, dismissal, Escape), drag and
drop by keyboard and screen reader, and selection semantics.

`n/a` is for tests of how React or the DOM does it rather than of what a
user or assistive technology gets: refs, SSR and hydration, prop merging and
DOM prop filtering, React warnings, class names and render props, render
counts, browser quirks (iOS Safari, iframes, shadow DOM, jsdom), positioning
math. Each `n/a` says why.

`ported` names a craft_ui test that checks the same behavior; it keeps
React Aria's wording in the ledger, not in the test name. `gap` says what is
missing. `todo` is not yet judged.

`tests/react_aria_ledger.rs` checks that the inventory count matches, every id is unique, every `ported`
line names a `fn` that exists in its file, every `n/a` and `gap` gives a
reason, and that `gap` + `todo` never grows past `OPEN_AT_MOST`.

To regenerate a ledger from a newer react-spectrum commit, keep the
classified lines, add new ids as `todo`, and update `INVENTORY_CASES`.

## Ported means a story case

A case is ported as a story case in `gallery/tests/cases/<group>.rs`,
played on the component's story (`play(Story::X, steps)`), so it shows in
the gallery's test explorer with each step and check. Its line cites it as
`gallery/tests/cases/<group>.rs::<fn>`. The story language has the checks
accessibility needs: `C::aria("option \"Two\" [selected]")` (a line of
the ARIA snapshot), `C::position(name, place, of)`, `C::active(name)` (focus
or the active descendant), `C::controls(name, role, target)` (the exact
mounted popup, not just an expanded state), `C::announced(text)`, besides `focused`,
`selected`, `checked`, `expanded` and `value`. Lines that cite a test in
`tests/` are older; `BESIDE_STORIES_AT_MOST` counts them and only goes down.
